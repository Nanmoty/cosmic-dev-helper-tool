//! JAR 扫描：顶层/嵌套 jar、class 索引与去重胜者选择。

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::time::UNIX_EPOCH;

use rayon::prelude::*;
use walkdir::WalkDir;
use zip::ZipArchive;

use cosmic_common::error::{CosmicError, Warning};
use cosmic_common::progress::Reporter;
use cosmic_common::utils::{is_sources_jar, sha256_file, sha256_hex};

const SKIP_DIRS: [&str; 8] = [
    "db",
    "logs",
    ".git",
    "target",
    "node_modules",
    "build",
    "out",
    ".gradle",
];

/// 单个 class 的索引信息。
#[derive(Debug, Clone)]
pub struct ScannedClass {
    /// FQCN。
    pub class_name: String,
    /// 简单名（含 `$` 内部类后缀）。
    pub simple_name: String,
    /// 包名（默认包为空串）。
    pub package_name: String,
    /// jar 内 entry。
    pub class_entry: String,
}

/// 一个 jar（顶层或嵌套）的扫描结果。
#[derive(Debug, Clone)]
pub struct ScannedJar {
    /// `sha256(relative_path)`。
    pub id: String,
    /// jar 文件名。
    pub jar_name: String,
    /// 文件路径（嵌套为 `outer.jar!/inner.jar`）。
    pub file_path: String,
    /// 相对 `lib_dir` 的路径（嵌套用 `!` 连接）。
    pub relative_path: String,
    /// 内容 SHA-256。
    pub sha256: String,
    /// 最后修改时间（Unix 毫秒，嵌套继承外层）。
    pub mtime_ms: i64,
    /// 是否 `-sources.jar`。
    pub is_sources: bool,
    /// 嵌套深度（顶层 0）。
    pub depth: usize,
    /// 类列表。
    pub classes: Vec<ScannedClass>,
}

/// 扫描汇总。
#[derive(Debug, Default)]
pub struct ScanSummary {
    /// 成功扫描的 jar。
    pub jars: Vec<ScannedJar>,
    /// 被跳过的 jar 数（损坏、读取失败、嵌套过深）。
    pub skipped_jars: usize,
}

struct JarMeta {
    id: String,
    jar_name: String,
    file_path: String,
    relative_path: String,
    sha256: String,
    mtime_ms: i64,
    depth: usize,
}

struct NestedEntry {
    jar_name: String,
    file_path: String,
    relative_path: String,
    bytes: Vec<u8>,
}

struct ArchiveContent {
    classes: Vec<ScannedClass>,
    nested: Vec<NestedEntry>,
    skipped: usize,
}

struct TopScan {
    jars: Vec<ScannedJar>,
    skipped: usize,
}

/// 发现 `lib_dir` 下所有顶层 `*.jar`（跳过工具自有目录）。
pub fn discover_jars(lib_dir: &Path, reporter: &Reporter) -> Result<Vec<PathBuf>, CosmicError> {
    let mut paths = Vec::new();
    let walker = WalkDir::new(lib_dir)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| entry.depth() == 0 || !is_skipped_dir(entry));
    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                reporter.debug("lib.scan", &format!("遍历目录失败：{err}"));
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let is_jar = entry
            .path()
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("jar"))
            .unwrap_or(false);
        if is_jar {
            paths.push(entry.into_path());
        }
    }
    paths.sort();
    Ok(paths)
}

fn is_skipped_dir(entry: &walkdir::DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    entry
        .file_name()
        .to_str()
        .map(|name| {
            let lower = name.to_ascii_lowercase();
            SKIP_DIRS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

/// 并行扫描全部顶层 jar（包含嵌套 jar）。
pub fn scan_all(
    lib_dir: &Path,
    paths: &[PathBuf],
    threads: usize,
    max_depth: usize,
    reporter: &Reporter,
) -> Result<ScanSummary, CosmicError> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .build()
        .map_err(|err| CosmicError::internal(format!("创建扫描线程池失败：{err}")))?;
    let done = AtomicUsize::new(0);
    let total = paths.len();
    let results: Vec<TopScan> = pool.install(|| {
        paths
            .par_iter()
            .map(|path| {
                let result = scan_top(path, lib_dir, max_depth, reporter);
                let current = done.fetch_add(1, AtomicOrdering::Relaxed) + 1;
                reporter.progress(
                    "lib.scan",
                    Some(current as u64),
                    Some(total as u64),
                    path.file_name().and_then(|name| name.to_str()),
                );
                result
            })
            .collect()
    });
    let mut summary = ScanSummary::default();
    for result in results {
        summary.jars.extend(result.jars);
        summary.skipped_jars += result.skipped;
    }
    summary
        .jars
        .sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(summary)
}

fn scan_top(path: &Path, lib_dir: &Path, max_depth: usize, reporter: &Reporter) -> TopScan {
    let display = path.display().to_string();
    let relative_path = relative_slash(path, lib_dir);
    let jar_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| relative_path.clone());
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(err) => {
            reporter.warning(
                &Warning::new(
                    "JAR_READ_FAILED",
                    format!("无法读取 jar：{jar_name}（{err}）"),
                )
                .with_path(&relative_path),
            );
            return TopScan {
                jars: Vec::new(),
                skipped: 1,
            };
        }
    };
    let mtime_ms = mtime_millis(&metadata);
    let sha256 = match sha256_file(path) {
        Ok(sha) => sha,
        Err(err) => {
            reporter.warning(
                &Warning::new(
                    "JAR_READ_FAILED",
                    format!("计算 jar SHA-256 失败：{jar_name}（{err}）"),
                )
                .with_path(&relative_path),
            );
            return TopScan {
                jars: Vec::new(),
                skipped: 1,
            };
        }
    };
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) => {
            reporter.warning(
                &Warning::new(
                    "JAR_READ_FAILED",
                    format!("无法打开 jar：{jar_name}（{err}）"),
                )
                .with_path(&relative_path),
            );
            return TopScan {
                jars: Vec::new(),
                skipped: 1,
            };
        }
    };
    let mut archive = match ZipArchive::new(file) {
        Ok(archive) => archive,
        Err(err) => {
            reporter.warning(
                &Warning::new("JAR_CORRUPT", format!("jar 无法解析：{jar_name}（{err}）"))
                    .with_path(&relative_path),
            );
            return TopScan {
                jars: Vec::new(),
                skipped: 1,
            };
        }
    };
    let meta = JarMeta {
        id: sha256_hex(relative_path.as_bytes()),
        jar_name,
        file_path: display,
        relative_path,
        sha256,
        mtime_ms,
        depth: 0,
    };
    let content = match scan_archive(&mut archive, &meta, max_depth, reporter) {
        Ok(content) => content,
        Err(err) => {
            reporter.warning(
                &Warning::new(
                    "JAR_CORRUPT",
                    format!("读取 jar 条目失败：{}（{err}）", meta.jar_name),
                )
                .with_path(&meta.relative_path),
            );
            return TopScan {
                jars: Vec::new(),
                skipped: 1,
            };
        }
    };
    let mut jars = vec![ScannedJar {
        id: meta.id.clone(),
        jar_name: meta.jar_name.clone(),
        file_path: meta.file_path.clone(),
        relative_path: meta.relative_path.clone(),
        sha256: meta.sha256.clone(),
        mtime_ms: meta.mtime_ms,
        is_sources: is_sources_jar(&meta.jar_name),
        depth: meta.depth,
        classes: content.classes,
    }];
    let mut skipped = content.skipped;
    for nested in content.nested {
        let nested_meta = JarMeta {
            id: sha256_hex(nested.relative_path.as_bytes()),
            jar_name: nested.jar_name,
            file_path: nested.file_path,
            relative_path: nested.relative_path,
            sha256: sha256_hex(&nested.bytes),
            mtime_ms: meta.mtime_ms,
            depth: meta.depth + 1,
        };
        scan_nested_bytes(
            &nested.bytes,
            &nested_meta,
            max_depth,
            reporter,
            &mut jars,
            &mut skipped,
        );
    }
    TopScan { jars, skipped }
}

fn scan_nested_bytes(
    bytes: &[u8],
    meta: &JarMeta,
    max_depth: usize,
    reporter: &Reporter,
    jars: &mut Vec<ScannedJar>,
    skipped: &mut usize,
) {
    let mut archive = match ZipArchive::new(Cursor::new(bytes)) {
        Ok(archive) => archive,
        Err(err) => {
            reporter.warning(
                &Warning::new(
                    "JAR_CORRUPT",
                    format!("嵌套 jar 无法解析：{}（{err}）", meta.relative_path),
                )
                .with_path(&meta.relative_path),
            );
            *skipped += 1;
            return;
        }
    };
    let content = match scan_archive(&mut archive, meta, max_depth, reporter) {
        Ok(content) => content,
        Err(err) => {
            reporter.warning(
                &Warning::new(
                    "JAR_CORRUPT",
                    format!("读取嵌套 jar 条目失败：{}（{err}）", meta.relative_path),
                )
                .with_path(&meta.relative_path),
            );
            *skipped += 1;
            return;
        }
    };
    *skipped += content.skipped;
    jars.push(ScannedJar {
        id: meta.id.clone(),
        jar_name: meta.jar_name.clone(),
        file_path: meta.file_path.clone(),
        relative_path: meta.relative_path.clone(),
        sha256: meta.sha256.clone(),
        mtime_ms: meta.mtime_ms,
        is_sources: is_sources_jar(&meta.jar_name),
        depth: meta.depth,
        classes: content.classes,
    });
    for nested in content.nested {
        let nested_meta = JarMeta {
            id: sha256_hex(nested.relative_path.as_bytes()),
            jar_name: nested.jar_name,
            file_path: nested.file_path,
            relative_path: nested.relative_path,
            sha256: sha256_hex(&nested.bytes),
            mtime_ms: meta.mtime_ms,
            depth: meta.depth + 1,
        };
        scan_nested_bytes(
            &nested.bytes,
            &nested_meta,
            max_depth,
            reporter,
            jars,
            skipped,
        );
    }
}

fn scan_archive<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    meta: &JarMeta,
    max_depth: usize,
    reporter: &Reporter,
) -> Result<ArchiveContent, zip::result::ZipError> {
    let mut content = ArchiveContent {
        classes: Vec::new(),
        nested: Vec::new(),
        skipped: 0,
    };
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let entry_name = entry.name()?.to_string();
        let lower = entry_name.to_ascii_lowercase();
        if lower.ends_with(".class") {
            if !safe_entry_name(&entry_name) || lower.starts_with("meta-inf/versions/") {
                continue;
            }
            let file_name = entry_name.rsplit('/').next().unwrap_or(&entry_name);
            if file_name == "module-info.class" {
                continue;
            }
            if let Some(class) = class_from_entry(&entry_name) {
                content.classes.push(class);
            }
            continue;
        }
        if !lower.ends_with(".jar") {
            continue;
        }
        let relative_path = format!("{}!{}", meta.relative_path, entry_name);
        if !safe_entry_name(&entry_name) {
            reporter.warning(
                &Warning::new(
                    "JAR_CORRUPT",
                    format!("跳过不安全的嵌套 jar 路径：{relative_path}"),
                )
                .with_path(&meta.relative_path),
            );
            content.skipped += 1;
            continue;
        }
        if meta.depth + 1 > max_depth {
            reporter.warning(
                &Warning::new(
                    "NESTED_JAR_TOO_DEEP",
                    format!("嵌套层数超过 {max_depth}，跳过：{relative_path}"),
                )
                .with_path(&relative_path),
            );
            content.skipped += 1;
            continue;
        }
        let mut bytes = Vec::new();
        if let Err(err) = entry.read_to_end(&mut bytes) {
            reporter.warning(
                &Warning::new(
                    "JAR_CORRUPT",
                    format!("读取嵌套 jar 失败：{relative_path}（{err}）"),
                )
                .with_path(&relative_path),
            );
            content.skipped += 1;
            continue;
        }
        let jar_name = entry_name
            .rsplit('/')
            .next()
            .unwrap_or(&entry_name)
            .to_string();
        content.nested.push(NestedEntry {
            jar_name,
            file_path: format!("{}!{}", meta.file_path, entry_name),
            relative_path,
            bytes,
        });
    }
    Ok(content)
}

fn class_from_entry(entry_name: &str) -> Option<ScannedClass> {
    let stem = entry_name.strip_suffix(".class")?;
    let parts: Vec<&str> = stem.split('/').collect();
    let simple_name = *parts.last()?;
    if simple_name.is_empty() || simple_name.contains('.') {
        return None;
    }
    let package_name = parts[..parts.len() - 1].join(".");
    let class_name = if package_name.is_empty() {
        simple_name.to_string()
    } else {
        format!("{package_name}.{simple_name}")
    };
    Some(ScannedClass {
        class_name,
        simple_name: simple_name.to_string(),
        package_name,
        class_entry: entry_name.to_string(),
    })
}

fn safe_entry_name(name: &str) -> bool {
    !name.starts_with('/')
        && !name.starts_with('\\')
        && !name.contains('\\')
        && !name.contains(':')
        && name
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

fn relative_slash(path: &Path, base: &Path) -> String {
    let relative = path.strip_prefix(base).unwrap_or(path);
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().to_string()),
            Component::CurDir => {}
            other => parts.push(other.as_os_str().to_string_lossy().to_string()),
        }
    }
    parts.join("/")
}

fn mtime_millis(metadata: &std::fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// 全部类的候选构建（class_name → 候选列表）。
pub fn class_candidates(jars: &[ScannedJar]) -> HashMap<&str, Vec<(&ScannedJar, &ScannedClass)>> {
    let mut map: HashMap<&str, Vec<(&ScannedJar, &ScannedClass)>> = HashMap::new();
    for jar in jars {
        for class in &jar.classes {
            map.entry(class.class_name.as_str())
                .or_default()
                .push((jar, class));
        }
    }
    map
}

/// 按设计规则选出胜者：mtime 新 → 非 sources → relative_path 字典序小。
pub fn pick_winner<'a>(
    candidates: &[(&'a ScannedJar, &'a ScannedClass)],
) -> Option<(&'a ScannedJar, &'a ScannedClass)> {
    candidates.iter().copied().min_by(compare_candidates)
}

fn compare_candidates(
    a: &(&ScannedJar, &ScannedClass),
    b: &(&ScannedJar, &ScannedClass),
) -> Ordering {
    b.0.mtime_ms
        .cmp(&a.0.mtime_ms)
        .then(a.0.is_sources.cmp(&b.0.is_sources))
        .then(a.0.relative_path.cmp(&b.0.relative_path))
}

/// 全量去重后的胜者列表，按类名排序。
pub fn dedupe_classes(jars: &[ScannedJar]) -> Vec<(&ScannedJar, &ScannedClass)> {
    let mut winners: Vec<(&ScannedJar, &ScannedClass)> = class_candidates(jars)
        .into_values()
        .filter_map(|candidates| pick_winner(&candidates))
        .collect();
    winners.sort_by(|a, b| a.1.class_name.cmp(&b.1.class_name));
    winners
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn write_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in entries {
            writer.start_file(*name, options).expect("start");
            writer.write_all(bytes).expect("write");
        }
        writer.finish().expect("finish").into_inner()
    }

    fn test_reporter(dir: &Path) -> Reporter {
        let logger = cosmic_common::logging::Logger::new(
            dir,
            cosmic_common::logging::LogLevel::Error,
            "test",
        );
        Reporter::new(true, false, logger)
    }

    #[test]
    fn scans_classes_and_nested_jars() {
        let inner = write_zip(&[("p/Inner.class", b"x")]);
        let outer = write_zip(&[
            ("p/Outer.class", b"x"),
            ("module-info.class", b"x"),
            ("META-INF/versions/11/p/Old.class", b"x"),
            ("lib/inner.jar", inner.as_slice()),
        ]);
        let dir = tempfile::TempDir::new().expect("tempdir");
        let lib = dir.path();
        std::fs::write(lib.join("outer.jar"), &outer).expect("write outer");
        let reporter = test_reporter(lib);
        let paths = discover_jars(lib, &reporter).expect("discover");
        assert_eq!(paths.len(), 1);
        let summary = scan_all(lib, &paths, 2, 2, &reporter).expect("scan");
        assert_eq!(summary.jars.len(), 2);
        assert_eq!(summary.skipped_jars, 0);
        let names: Vec<&str> = summary
            .jars
            .iter()
            .flat_map(|jar| jar.classes.iter().map(|c| c.class_name.as_str()))
            .collect();
        assert!(names.contains(&"p.Outer"));
        assert!(names.contains(&"p.Inner"));
        assert!(!names.iter().any(|name| name.contains("module-info")));
        assert!(!names.iter().any(|name| name.contains("p.Old")));
        let nested = summary
            .jars
            .iter()
            .find(|jar| jar.depth == 1)
            .expect("nested");
        assert!(nested.relative_path.contains("outer.jar!lib/inner.jar"));
    }

    #[test]
    fn respects_max_nested_depth() {
        let level2 = write_zip(&[("c/Deep.class", b"x")]);
        let level1 = write_zip(&[("b/Mid.class", b"x"), ("deep.jar", level2.as_slice())]);
        let outer = write_zip(&[("a/Top.class", b"x"), ("mid.jar", level1.as_slice())]);
        let dir = tempfile::TempDir::new().expect("tempdir");
        let lib = dir.path();
        std::fs::write(lib.join("outer.jar"), &outer).expect("write");
        let reporter = test_reporter(lib);
        let paths = discover_jars(lib, &reporter).expect("discover");
        let summary = scan_all(lib, &paths, 1, 1, &reporter).expect("scan");
        assert_eq!(summary.jars.len(), 2);
        assert_eq!(summary.skipped_jars, 1);
    }

    #[test]
    fn dedupe_prefers_newest_then_non_sources_then_path() {
        let class = |name: &str| ScannedClass {
            class_name: name.to_string(),
            simple_name: name.to_string(),
            package_name: String::new(),
            class_entry: format!("{name}.class"),
        };
        let jar = |id: &str, rel: &str, mtime: i64, sources: bool| ScannedJar {
            id: id.to_string(),
            jar_name: rel.rsplit('/').next().unwrap_or(rel).to_string(),
            file_path: rel.to_string(),
            relative_path: rel.to_string(),
            sha256: id.to_string(),
            mtime_ms: mtime,
            is_sources: sources,
            depth: 0,
            classes: vec![class("a.A")],
        };
        let jars = vec![
            jar("1", "z/a-sources.jar", 300, true),
            jar("2", "a/a.jar", 300, false),
            jar("3", "b/b.jar", 200, false),
        ];
        let winners = dedupe_classes(&jars);
        assert_eq!(winners.len(), 1);
        assert_eq!(winners[0].0.id, "2");
    }

    #[test]
    fn unsafe_and_dot_names_are_rejected() {
        assert!(safe_entry_name("a/b/C.class"));
        assert!(!safe_entry_name("/abs.class"));
        assert!(!safe_entry_name("../x.class"));
        assert!(!safe_entry_name("a\\b.class"));
        assert!(!safe_entry_name("C:/x.class"));
        assert!(class_from_entry("a/B.class").is_some());
        assert!(class_from_entry("bad/.class").is_none());
    }
}
