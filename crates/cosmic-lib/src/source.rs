//! `lib find` / `lib source` 的源码定位、sources.jar 搜索与 CFR 反编译。

use std::fs::{self, File};
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use walkdir::WalkDir;
use zip::ZipArchive;

use cosmic_common::error::{CosmicError, Warning};
use cosmic_common::utils::{is_sources_jar, source_stem};

use crate::db::{self, ClassRow, StoredJar};
use crate::{LibContext, LibSourceResult};

const CFR_TIMEOUT: Duration = Duration::from_secs(120);
const EMBEDDED_CFR_JAR: &[u8] = include_bytes!("../assets/cfr.jar");
const SKIP_SOURCE_DIRS: [&str; 7] = [
    "target",
    "build",
    "out",
    "node_modules",
    ".git",
    "db",
    "logs",
];

/// 项目源码查找结果。
pub struct ProjectSource {
    /// 选中的源码文件。
    pub path: PathBuf,
    /// 候选数量。
    pub candidates: usize,
}

/// 拆分 FQCN 为 (package, simple)。
pub(crate) fn split_class_name(class_name: &str) -> Option<(String, String)> {
    let trimmed = class_name.trim();
    if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
        return None;
    }
    match trimmed.rsplit_once('.') {
        Some((package, simple)) => {
            if package.is_empty()
                || simple.is_empty()
                || package.split('.').any(|segment| segment.is_empty())
            {
                return None;
            }
            Some((package.to_string(), simple.to_string()))
        }
        None => Some((String::new(), trimmed.to_string())),
    }
}

/// 由 FQCN 推导 (class entry, 源码相对路径)。
pub(crate) fn entry_paths(class_name: &str) -> Option<(String, String)> {
    let (package, simple) = split_class_name(class_name)?;
    let package_path = package.replace('.', "/");
    let class_entry = if package_path.is_empty() {
        format!("{simple}.class")
    } else {
        format!("{package_path}/{simple}.class")
    };
    let source_rel = if package_path.is_empty() {
        format!("{}.java", source_stem(&simple))
    } else {
        format!("{package_path}/{}.java", source_stem(&simple))
    };
    Some((class_entry, source_rel))
}

/// 嵌套深度：`!` 的个数。
pub(crate) fn nested_depth(relative_path: &str) -> usize {
    relative_path.matches('!').count()
}

fn top_relative(relative_path: &str) -> &str {
    relative_path.split('!').next().unwrap_or(relative_path)
}

fn top_jar_name(relative_path: &str) -> &str {
    top_relative(relative_path)
        .rsplit('/')
        .next()
        .unwrap_or_default()
}

fn dir_of(relative_path: &str) -> &str {
    let top = top_relative(relative_path);
    match top.rfind('/') {
        Some(index) => &top[..index],
        None => "",
    }
}

fn artifact_prefix(jar_file_name: &str) -> String {
    let lower = jar_file_name.to_ascii_lowercase();
    let base = lower.strip_suffix(".jar").unwrap_or(&lower);
    let base = base.strip_suffix("-sources").unwrap_or(base);
    base.to_string()
}

/// 是否同目录、同 artifact 前缀。
pub(crate) fn same_artifact(a: &StoredJar, b: &StoredJar) -> bool {
    dir_of(&a.relative_path) == dir_of(&b.relative_path)
        && artifact_prefix(top_jar_name(&a.relative_path))
            == artifact_prefix(top_jar_name(&b.relative_path))
}

/// 在 workspace 下查找外部类 `.java`。
pub fn find_project_source(workspace: &Path, class_name: &str) -> Option<ProjectSource> {
    let (package, simple) = split_class_name(class_name)?;
    let stem = source_stem(&simple);
    let file_name = format!("{stem}.java");
    let relative = if package.is_empty() {
        file_name.clone()
    } else {
        format!("{}/{file_name}", package.replace('.', "/"))
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    let direct = workspace
        .join("src")
        .join("main")
        .join("java")
        .join(&relative);
    if direct.is_file() {
        candidates.push(direct);
    }
    let generic = workspace.join(&relative);
    if generic.is_file() {
        candidates.push(generic);
    }
    if !package.is_empty() {
        let suffix = format!("/{relative}");
        let walker = WalkDir::new(workspace)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| entry.depth() == 0 || !is_skipped_source_dir(entry));
        for entry in walker.flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if path.file_name().and_then(|name| name.to_str()) != Some(file_name.as_str()) {
                continue;
            }
            let normalized = path.to_string_lossy().replace('\\', "/");
            if normalized.ends_with(&suffix) {
                candidates.push(path.to_path_buf());
            }
        }
    }
    candidates.sort_by(|a, b| {
        a.as_os_str()
            .len()
            .cmp(&b.as_os_str().len())
            .then_with(|| a.cmp(b))
    });
    candidates.dedup();
    let count = candidates.len();
    candidates.into_iter().next().map(|path| ProjectSource {
        path,
        candidates: count,
    })
}

fn is_skipped_source_dir(entry: &walkdir::DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    entry
        .file_name()
        .to_str()
        .map(|name| {
            let lower = name.to_ascii_lowercase();
            SKIP_SOURCE_DIRS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

/// `--jar-name` 匹配：先相对路径精确，再 jar 名。
pub fn resolve_jar_arg(conn: &Connection, jar_arg: &str) -> Result<StoredJar, CosmicError> {
    let jars = db::load_jars(conn)?;
    let exact: Vec<StoredJar> = jars
        .iter()
        .filter(|jar| jar.relative_path == jar_arg)
        .cloned()
        .collect();
    if let Some(jar) = exact.into_iter().next() {
        return Ok(jar);
    }
    let by_name: Vec<StoredJar> = jars
        .into_iter()
        .filter(|jar| jar.jar_name == jar_arg)
        .collect();
    match by_name.len() {
        0 => Err(
            CosmicError::new("JAR_NOT_FOUND", format!("未找到 jar：{jar_arg}"))
                .with_details(serde_json::json!({ "jarName": jar_arg }))
                .with_hint("先运行 `cosmic-dev-helper lib sync`，或检查 --jar-name 取值。"),
        ),
        1 => Ok(by_name.into_iter().next().unwrap_or_else(|| unreachable!())),
        _ => Err(ambiguous_jar(jar_arg, &by_name)),
    }
}

fn ambiguous_jar(jar_arg: &str, jars: &[StoredJar]) -> CosmicError {
    let candidates: Vec<String> = jars.iter().map(|jar| jar.relative_path.clone()).collect();
    CosmicError::new(
        "JAR_AMBIGUOUS",
        format!("jar 名称匹配到多个 jar：{jar_arg}"),
    )
    .with_details(serde_json::json!({ "jarName": jar_arg, "candidates": candidates }))
    .with_hint("使用 --jar-name 指定相对路径（嵌套路径用 `!`），或改用 --jar-id。")
}

fn resolve_jar_id(conn: &Connection, jar_id: &str) -> Result<StoredJar, CosmicError> {
    match db::jar_by_id(conn, jar_id)? {
        Some(jar) => Ok(jar),
        None => Err(
            CosmicError::new("JAR_NOT_FOUND", format!("未找到 jar：{jar_id}"))
                .with_details(serde_json::json!({ "jarId": jar_id }))
                .with_hint("先运行 `cosmic-dev-helper lib sync`，或检查 --jar-id 取值。"),
        ),
    }
}

/// 读取 jar 内 entry；不存在返回 `None`。
pub fn read_jar_entry(jar: &StoredJar, entry: &str) -> Result<Option<Vec<u8>>, CosmicError> {
    entry_to_path(entry)?;
    let parts: Vec<&str> = jar.file_path.split('!').collect();
    let Some(top) = parts.first() else {
        return Err(jar_read_failed(jar, "jar 路径为空"));
    };
    let top_path = Path::new(top);
    if parts.len() == 1 {
        let file = File::open(top_path).map_err(|err| {
            jar_read_failed(jar, &format!("无法打开 {}（{err}）", top_path.display()))
        })?;
        let mut archive = ZipArchive::new(file)
            .map_err(|err| jar_read_failed(jar, &format!("jar 无法解析（{err}）")))?;
        return read_zip_entry(&mut archive, entry, jar);
    }
    let file = File::open(top_path).map_err(|err| {
        jar_read_failed(jar, &format!("无法打开 {}（{err}）", top_path.display()))
    })?;
    let mut archive = ZipArchive::new(file)
        .map_err(|err| jar_read_failed(jar, &format!("jar 无法解析（{err}）")))?;
    let mut data = read_nested_entry(&mut archive, parts[1], jar)?;
    for part in &parts[2..] {
        let mut archive = ZipArchive::new(Cursor::new(data))
            .map_err(|err| jar_read_failed(jar, &format!("嵌套 jar 无法解析（{err}）")))?;
        data = read_nested_entry(&mut archive, part, jar)?;
    }
    let mut archive = ZipArchive::new(Cursor::new(data))
        .map_err(|err| jar_read_failed(jar, &format!("嵌套 jar 无法解析（{err}）")))?;
    read_zip_entry(&mut archive, entry, jar)
}

fn read_zip_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    entry: &str,
    jar: &StoredJar,
) -> Result<Option<Vec<u8>>, CosmicError> {
    match archive.by_name(entry) {
        Ok(mut file) => {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)
                .map_err(|err| jar_read_failed(jar, &format!("读取 {entry} 失败（{err}）")))?;
            Ok(Some(bytes))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(err) => Err(jar_read_failed(
            jar,
            &format!("读取 entry {entry} 失败（{err}）"),
        )),
    }
}

fn read_nested_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    entry: &str,
    jar: &StoredJar,
) -> Result<Vec<u8>, CosmicError> {
    entry_to_path(entry)?;
    match archive.by_name(entry) {
        Ok(mut file) => {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map_err(|err| {
                jar_read_failed(jar, &format!("读取嵌套 jar {entry} 失败（{err}）"))
            })?;
            Ok(bytes)
        }
        Err(err) => Err(jar_read_failed(
            jar,
            &format!("嵌套 jar {entry} 缺失或不可读（{err}）"),
        )),
    }
}

fn jar_read_failed(jar: &StoredJar, detail: &str) -> CosmicError {
    CosmicError::new(
        "JAR_READ_FAILED",
        format!("无法读取 jar {}：{detail}", jar.relative_path),
    )
    .with_details(serde_json::json!({
        "jar": jar.relative_path,
        "filePath": jar.file_path,
    }))
}

fn entry_to_path(entry: &str) -> Result<PathBuf, CosmicError> {
    let mut path = PathBuf::new();
    for segment in entry.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.contains('\\')
            || segment.contains(':')
        {
            return Err(
                CosmicError::new("JAR_READ_FAILED", format!("非法 jar entry：{entry}"))
                    .with_details(serde_json::json!({ "entry": entry })),
            );
        }
        path.push(segment);
    }
    Ok(path)
}

fn java_source_from_jar(jar: &StoredJar, class_name: &str) -> Result<Option<String>, CosmicError> {
    let Some((_, source_rel)) = entry_paths(class_name) else {
        return Ok(None);
    };
    Ok(read_jar_entry(jar, &source_rel)?.map(|bytes| String::from_utf8_lossy(&bytes).to_string()))
}

/// 命中的缓存源码。
pub struct CachedSource {
    /// 源码全文。
    pub source: String,
    /// 实际来源 jar。
    pub jar: StoredJar,
}

/// 校验并读取缓存行。
pub fn valid_cached_source(
    conn: &Connection,
    class_name: &str,
    class_jar: Option<&StoredJar>,
    jar_filter: Option<&StoredJar>,
) -> Result<Option<CachedSource>, CosmicError> {
    let rows = db::cache_rows_for_class(conn, class_name)?;
    let mut hits: Vec<CachedSource> = Vec::new();
    for row in rows {
        let (Some(jar_id), Some(cache_sha), Some(source)) =
            (row.jar_id, row.jar_sha256, row.source_code)
        else {
            continue;
        };
        let Some(jar) = db::jar_by_id(conn, &jar_id)? else {
            continue;
        };
        if jar.sha256 != cache_sha {
            continue;
        }
        if let Some(filter) = jar_filter {
            if jar.id != filter.id {
                continue;
            }
        } else if let Some(current) = class_jar {
            let from_current = jar.id == current.id;
            let from_sources = is_sources_jar(&jar.jar_name) && same_artifact(&jar, current);
            if !from_current && !from_sources {
                continue;
            }
        }
        hits.push(CachedSource { source, jar });
    }
    hits.sort_by(|a, b| {
        let a_current = class_jar.map(|jar| jar.id == a.jar.id).unwrap_or(false);
        let b_current = class_jar.map(|jar| jar.id == b.jar.id).unwrap_or(false);
        b_current
            .cmp(&a_current)
            .then_with(|| b.jar.id.cmp(&a.jar.id))
    });
    Ok(hits.into_iter().next())
}

/// sources.jar 候选：优先同目录、同 artifact 前缀。
pub fn source_jar_candidates(
    conn: &Connection,
    class_jar: Option<&StoredJar>,
    jar_filter: Option<&StoredJar>,
) -> Result<Vec<StoredJar>, CosmicError> {
    let mut all: Vec<StoredJar> = db::load_jars(conn)?
        .into_iter()
        .filter(|jar| is_sources_jar(&jar.jar_name))
        .collect();
    all.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    if let Some(filter) = jar_filter {
        if is_sources_jar(&filter.jar_name) {
            return Ok(vec![filter.clone()]);
        }
        return Ok(all
            .into_iter()
            .filter(|jar| same_artifact(jar, filter))
            .collect());
    }
    let Some(current) = class_jar else {
        return Ok(all);
    };
    let mut preferred = Vec::new();
    let mut rest = Vec::new();
    for jar in all {
        if same_artifact(&jar, current) {
            preferred.push(jar);
        } else {
            rest.push(jar);
        }
    }
    preferred.extend(rest);
    Ok(preferred)
}

fn sources_jar_present(conn: &Connection, class_jar: &StoredJar) -> Result<bool, CosmicError> {
    Ok(db::load_jars(conn)?
        .iter()
        .any(|jar| is_sources_jar(&jar.jar_name) && same_artifact(jar, class_jar)))
}

/// `lib find` 的轻量源码状态判定。
pub(crate) fn source_status(
    conn: &Connection,
    context: &LibContext<'_>,
    class_row: &ClassRow,
    class_jar: &StoredJar,
) -> Result<(&'static str, Option<String>), CosmicError> {
    if let Some(workspace) = context
        .workspace
        .as_deref()
        .filter(|workspace| workspace.is_dir())
        && let Some(found) = find_project_source(workspace, &class_row.class_name)
    {
        return Ok(("project", Some(found.path.display().to_string())));
    }
    if valid_cached_source(conn, &class_row.class_name, Some(class_jar), None)?.is_some() {
        return Ok(("cache", None));
    }
    if sources_jar_present(conn, class_jar)? {
        return Ok(("sources_jar_present", None));
    }
    Ok(("decompile", None))
}

/// 获取类源码。
pub fn source(
    context: &LibContext<'_>,
    class_name: &str,
    jar_id: Option<&str>,
    jar_name: Option<&str>,
    force: bool,
) -> Result<LibSourceResult, CosmicError> {
    let class_name = class_name.trim();
    if class_name.is_empty() {
        return Err(CosmicError::new("INVALID_ARGUMENT", "类名不能为空。")
            .with_hint("使用 --class 指定 FQCN。"));
    }
    context.validate_lib_dir()?;
    let mut conn = db::open_existing(&context.db_path)?;
    let class_row = db::class_row_by_name(&conn, class_name)?;
    let class_jar = match &class_row {
        Some(row) => db::jar_by_id(&conn, &row.jar_id)?,
        None => None,
    };
    let jar_id = jar_id.map(str::trim).filter(|value| !value.is_empty());
    let jar_name = jar_name.map(str::trim).filter(|value| !value.is_empty());
    if jar_id.is_some() && jar_name.is_some() {
        return Err(
            CosmicError::new("INVALID_ARGUMENT", "--jar-id 与 --jar-name 只能提供一个")
                .with_hint("二者都用于限定 jar，传入其一即可。"),
        );
    }
    let jar_filter = match (jar_id, jar_name) {
        (Some(id), None) => Some(resolve_jar_id(&conn, id)?),
        (None, Some(name)) => Some(resolve_jar_arg(&conn, name)?),
        (None, None) => None,
        (Some(_), Some(_)) => unreachable!(),
    };

    if let Some(workspace) = context
        .workspace
        .as_deref()
        .filter(|workspace| workspace.is_dir())
        && let Some(found) = find_project_source(workspace, class_name)
    {
        if found.candidates > 1 {
            context.reporter.warning(
                &Warning::new(
                    "AMBIGUOUS_PROJECT_SOURCE",
                    format!(
                        "项目源码存在 {} 个候选，使用：{}",
                        found.candidates,
                        found.path.display()
                    ),
                )
                .with_details(serde_json::json!({
                    "candidates": found.candidates,
                    "chosen": found.path.display().to_string(),
                }))
                .with_path(found.path.display().to_string()),
            );
        }
        let source = fs::read_to_string(&found.path).map_err(|err| {
            CosmicError::new(
                "LOCAL_FILE_READ_FAILED",
                format!("读取项目源码失败：{}", found.path.display()),
            )
            .with_details(serde_json::json!({
                "path": found.path.display().to_string(),
                "ioError": err.to_string(),
            }))
        })?;
        return Ok(build_result(
            class_name,
            "project",
            None,
            None,
            Some(found.path.display().to_string()),
            false,
            source,
        ));
    }

    if !force
        && let Some(hit) =
            valid_cached_source(&conn, class_name, class_jar.as_ref(), jar_filter.as_ref())?
    {
        return Ok(build_result(
            class_name,
            "cache",
            Some(&hit.jar),
            class_entry_of(&class_row, class_name),
            None,
            true,
            hit.source,
        ));
    }

    if let Some(filter) = jar_filter.as_ref()
        && is_sources_jar(&filter.jar_name)
    {
        return match java_source_from_jar(filter, class_name)? {
            Some(source) => {
                write_cache(&mut conn, class_name, filter, &source)?;
                Ok(build_result(
                    class_name,
                    "sources_jar",
                    Some(filter),
                    class_entry_of(&class_row, class_name),
                    None,
                    true,
                    source,
                ))
            }
            None => Err(source_not_found(class_name, Some(&filter.relative_path))),
        };
    }

    for jar in source_jar_candidates(&conn, class_jar.as_ref(), jar_filter.as_ref())? {
        if let Some(source) = java_source_from_jar(&jar, class_name)? {
            write_cache(&mut conn, class_name, &jar, &source)?;
            return Ok(build_result(
                class_name,
                "sources_jar",
                Some(&jar),
                class_entry_of(&class_row, class_name),
                None,
                true,
                source,
            ));
        }
    }

    let Some((default_entry, _)) = entry_paths(class_name) else {
        return Err(
            CosmicError::new("INVALID_ARGUMENT", format!("类名不合法：{class_name}"))
                .with_details(serde_json::json!({ "className": class_name }))
                .with_hint("使用点分隔的 FQCN，内部类保留 `$`。"),
        );
    };
    let (target_jar, class_entry) = if let Some(filter) = jar_filter.as_ref() {
        (filter.clone(), default_entry)
    } else if let Some(current) = class_jar.as_ref() {
        (
            current.clone(),
            class_entry_of(&class_row, class_name).unwrap_or(default_entry),
        )
    } else {
        return Err(
            CosmicError::new("LIB_CLASS_NOT_FOUND", format!("类不在索引：{class_name}"))
                .with_details(serde_json::json!({ "className": class_name }))
                .with_hint(
                    "运行 `cosmic-dev-helper lib init`/`cosmic-dev-helper lib sync`，或用 --jar-id/--jar-name 指定 jar。",
                ),
        );
    };

    let bytes = read_jar_entry(&target_jar, &class_entry)?;
    let Some(bytes) = bytes else {
        return if jar_filter.is_some() {
            Err(CosmicError::new(
                "JAR_NOT_FOUND",
                format!("jar 中不存在 class entry：{class_entry}"),
            )
            .with_details(serde_json::json!({
                "jar": target_jar.relative_path,
                "classEntry": class_entry,
            }))
            .with_hint("确认 jar 过滤条件与 --class 匹配。"))
        } else {
            Err(source_not_found(
                class_name,
                Some(&target_jar.relative_path),
            ))
        };
    };
    let source = run_cfr(context, class_name, &class_entry, &bytes)?;
    write_cache(&mut conn, class_name, &target_jar, &source)?;
    Ok(build_result(
        class_name,
        "decompile",
        Some(&target_jar),
        Some(class_entry),
        None,
        true,
        source,
    ))
}

/// 构造 `lib source` 输出，统一计算行数。
fn build_result(
    class_name: &str,
    source_type: &str,
    jar: Option<&StoredJar>,
    class_entry: Option<String>,
    source_path: Option<String>,
    cached: bool,
    source: String,
) -> LibSourceResult {
    let package_name = split_class_name(class_name)
        .map(|(package, _)| package)
        .unwrap_or_default();
    let total_lines = source.lines().count();
    LibSourceResult {
        class_name: class_name.to_string(),
        package_name,
        source_info: crate::LibSourceInfo {
            source_type: source_type.to_string(),
            jar_id: jar.map(|jar| jar.id.clone()),
            jar_name: jar.map(|jar| jar.jar_name.clone()),
            jar_sha256: jar.map(|jar| jar.sha256.clone()),
            class_entry,
            source_path,
            cached,
            total_lines,
            returned_lines: total_lines,
            truncated: false,
        },
        source,
    }
}

fn class_entry_of(class_row: &Option<ClassRow>, class_name: &str) -> Option<String> {
    class_row
        .as_ref()
        .and_then(|row| row.class_entry.clone())
        .or_else(|| entry_paths(class_name).map(|(entry, _)| entry))
}

fn source_not_found(class_name: &str, jar: Option<&str>) -> CosmicError {
    let mut details = serde_json::json!({ "className": class_name });
    if let Some(jar) = jar {
        details["jar"] = serde_json::Value::String(jar.to_string());
    }
    CosmicError::new("LIB_SOURCE_NOT_FOUND", format!("未找到源码：{class_name}"))
        .with_details(details)
        .with_hint("确认 --class/--jar-id/--jar-name，或检查 sources.jar 是否包含该类。")
}

fn write_cache(
    conn: &mut Connection,
    class_name: &str,
    jar: &StoredJar,
    source: &str,
) -> Result<(), CosmicError> {
    let tx = conn
        .transaction()
        .map_err(|err| CosmicError::new("DB_WRITE_FAILED", format!("SQLite 事务失败：{err}")))?;
    db::upsert_cache(&tx, class_name, &jar.id, &jar.jar_name, &jar.sha256, source)?;
    tx.commit()
        .map_err(|err| CosmicError::new("DB_WRITE_FAILED", format!("SQLite 提交失败：{err}")))?;
    Ok(())
}

fn resolve_cfr_jar(context: &LibContext<'_>, temp_dir: &Path) -> Result<PathBuf, CosmicError> {
    if let Some(path) = &context.cfr_jar {
        if !path.is_file() {
            return Err(CosmicError::new(
                "DECOMPILER_UNAVAILABLE",
                format!("CFR jar 不存在：{}", path.display()),
            )
            .with_details(serde_json::json!({
                "cfrJar": path.display().to_string(),
            }))
            .with_hint("移除 config.json 中的 cfrJar 配置以使用内置 CFR，或修正 cfrJar 路径。"));
        }
        return Ok(path.clone());
    }
    let embedded = temp_dir.join("cfr.jar");
    fs::write(&embedded, EMBEDDED_CFR_JAR)
        .map_err(|err| CosmicError::internal(format!("写入内置 CFR 失败：{err}")))?;
    Ok(embedded)
}

fn run_cfr(
    context: &LibContext<'_>,
    class_name: &str,
    class_entry: &str,
    class_bytes: &[u8],
) -> Result<String, CosmicError> {
    let temp = tempfile::TempDir::new()
        .map_err(|err| CosmicError::internal(format!("创建反编译临时目录失败：{err}")))?;
    let cfr_jar = resolve_cfr_jar(context, temp.path())?;
    let class_path = temp
        .path()
        .join("classes")
        .join(entry_to_path(class_entry)?);
    if let Some(parent) = class_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| CosmicError::internal(format!("创建临时 class 目录失败：{err}")))?;
    }
    fs::write(&class_path, class_bytes)
        .map_err(|err| CosmicError::internal(format!("写入临时 class 文件失败：{err}")))?;
    let out_dir = temp.path().join("out");
    fs::create_dir_all(&out_dir)
        .map_err(|err| CosmicError::internal(format!("创建反编译输出目录失败：{err}")))?;
    let stderr_path = temp.path().join("cfr-stderr.log");
    let stderr_file = File::create(&stderr_path)
        .map_err(|err| CosmicError::internal(format!("创建 CFR 日志文件失败：{err}")))?;

    let mut child = Command::new(&context.java_path)
        .arg("-jar")
        .arg(&cfr_jar)
        .arg(&class_path)
        .arg("--outputdir")
        .arg(&out_dir)
        .arg("--silent")
        .arg("true")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(stderr_file))
        .spawn()
        .map_err(|err| {
            CosmicError::new(
                "DECOMPILER_UNAVAILABLE",
                format!("无法启动 java（{}）：{err}", context.java_path),
            )
            .with_details(serde_json::json!({ "javaPath": context.java_path }))
            .with_hint("检查 javaPath 配置，或确保 java 在 PATH 中。")
        })?;

    let deadline = Instant::now() + CFR_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(CosmicError::new(
                        "DECOMPILE_TIMEOUT",
                        format!("CFR 反编译超时（120s）：{class_name}"),
                    )
                    .with_details(serde_json::json!({ "className": class_name }))
                    .with_hint("检查 java/CFR 是否可执行，或稍后重试。"));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CosmicError::new(
                    "DECOMPILE_FAILED",
                    format!("等待 CFR 进程失败：{err}"),
                )
                .with_details(serde_json::json!({ "className": class_name })));
            }
        }
    };
    let stderr = fs::read(&stderr_path)
        .map(|bytes| cosmic_common::error::excerpt_bytes(&bytes, 2048))
        .unwrap_or_default();
    if !status.success() {
        return Err(CosmicError::new(
            "DECOMPILE_FAILED",
            format!("CFR 退出码 {:?}：{class_name}", status.code()),
        )
        .with_details(serde_json::json!({
            "className": class_name,
            "exitCode": status.code(),
            "stderr": stderr,
        })));
    }
    let Some(output) = find_cfr_output(&out_dir, class_name) else {
        return Err(CosmicError::new(
            "DECOMPILE_FAILED",
            format!("CFR 未生成源码文件：{class_name}"),
        )
        .with_details(serde_json::json!({
            "className": class_name,
            "exitCode": status.code(),
            "stderr": stderr,
        })));
    };
    fs::read_to_string(&output).map_err(|err| {
        CosmicError::new("DECOMPILE_FAILED", format!("读取反编译结果失败：{err}")).with_details(
            serde_json::json!({
                "className": class_name,
                "path": output.display().to_string(),
            }),
        )
    })
}

fn find_cfr_output(out_dir: &Path, class_name: &str) -> Option<PathBuf> {
    let (_, source_rel) = entry_paths(class_name)?;
    let stem = Path::new(&source_rel)
        .file_stem()
        .and_then(|stem| stem.to_str())?
        .to_string();
    let expected = out_dir.join(&source_rel);
    if expected.is_file() {
        return Some(expected);
    }
    let mut candidates: Vec<PathBuf> = WalkDir::new(out_dir)
        .follow_links(false)
        .into_iter()
        .flatten()
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.into_path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("java"))
                .unwrap_or(false)
        })
        .filter(|path| {
            let file_stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default();
            file_stem == stem || file_stem.starts_with(&format!("{stem}$"))
        })
        .collect();
    candidates.sort_by(|a, b| {
        a.as_os_str()
            .len()
            .cmp(&b.as_os_str().len())
            .then_with(|| a.cmp(b))
    });
    candidates.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_entry_paths() {
        assert_eq!(
            split_class_name("com.foo.Bar$Inner"),
            Some(("com.foo".to_string(), "Bar$Inner".to_string()))
        );
        assert_eq!(
            split_class_name("Bar"),
            Some((String::new(), "Bar".to_string()))
        );
        assert_eq!(split_class_name("a..B"), None);
        assert_eq!(split_class_name("../evil"), None);
        let (entry, source) = entry_paths("com.foo.Bar$Inner").expect("paths");
        assert_eq!(entry, "com/foo/Bar$Inner.class");
        assert_eq!(source, "com/foo/Bar.java");
    }

    #[test]
    fn artifact_pairs_sources_jars() {
        let jar = StoredJar {
            id: "1".to_string(),
            jar_name: "demo-api-1.0.jar".to_string(),
            file_path: "D:/lib/demo-api-1.0.jar".to_string(),
            relative_path: "a/demo-api-1.0.jar".to_string(),
            sha256: "x".to_string(),
        };
        let sources = StoredJar {
            id: "2".to_string(),
            jar_name: "demo-api-1.0-sources.jar".to_string(),
            file_path: "D:/lib/demo-api-1.0-sources.jar".to_string(),
            relative_path: "a/demo-api-1.0-sources.jar".to_string(),
            sha256: "y".to_string(),
        };
        let other = StoredJar {
            id: "3".to_string(),
            jar_name: "other-1.0-sources.jar".to_string(),
            file_path: "D:/lib/other-1.0-sources.jar".to_string(),
            relative_path: "a/other-1.0-sources.jar".to_string(),
            sha256: "z".to_string(),
        };
        assert!(same_artifact(&jar, &sources));
        assert!(!same_artifact(&jar, &other));
        assert_eq!(nested_depth("a/x.jar!b/y.jar!c/z.jar"), 2);
    }

    #[test]
    fn rejects_unsafe_entries() {
        assert!(entry_to_path("a/b/C.class").is_ok());
        assert!(entry_to_path("../C.class").is_err());
        assert!(entry_to_path("a\\b.class").is_err());
    }

    #[test]
    fn embedded_cfr_jar_is_valid_zip() {
        let archive =
            ZipArchive::new(Cursor::new(EMBEDDED_CFR_JAR)).expect("embedded cfr.jar should be zip");
        assert!(archive.len() > 100);
    }
}
