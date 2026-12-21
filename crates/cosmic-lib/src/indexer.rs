//! `lib init` / `lib sync`：扫描结果落库与增量同步。

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;

use chrono::{SecondsFormat, TimeZone, Utc};
use cosmic_common::error::{CosmicError, Warning};

use crate::db;
use crate::scan::{self, ScannedJar};
use crate::{LibContext, LibInitResult, LibSyncJarChange, LibSyncResult};

fn tx_error(err: rusqlite::Error) -> CosmicError {
    CosmicError::new("DB_WRITE_FAILED", format!("SQLite 事务失败：{err}"))
}

/// 差异 jar 的分类目录（相对 `lib_dir`，嵌套取外层）。
fn catalog_of(relative_path: &str) -> String {
    let top = relative_path.split('!').next().unwrap_or(relative_path);
    top.rsplit_once('/')
        .map(|(dir, _)| dir.to_string())
        .unwrap_or_default()
}

/// 扫描得到的毫秒时间戳转 UTC ISO-8601。
fn format_mtime(mtime_ms: i64) -> Option<String> {
    let millis = u32::try_from(mtime_ms.rem_euclid(1000)).ok()?;
    Utc.timestamp_opt(mtime_ms.div_euclid(1000), millis * 1_000_000)
        .single()
        .map(|time| time.to_rfc3339_opts(SecondsFormat::Secs, true))
}

fn added_change(jar: &ScannedJar) -> LibSyncJarChange {
    LibSyncJarChange {
        catalog: catalog_of(&jar.relative_path),
        jar_name: jar.jar_name.clone(),
        sha256: Some(jar.sha256.clone()),
        old_sha256: None,
        update_time: format_mtime(jar.mtime_ms),
    }
}

fn updated_change(old: &db::StoredJar, jar: &ScannedJar) -> LibSyncJarChange {
    LibSyncJarChange {
        catalog: catalog_of(&jar.relative_path),
        jar_name: jar.jar_name.clone(),
        sha256: Some(jar.sha256.clone()),
        old_sha256: Some(old.sha256.clone()),
        update_time: format_mtime(jar.mtime_ms),
    }
}

fn removed_change(jar: &db::StoredJar) -> LibSyncJarChange {
    LibSyncJarChange {
        catalog: catalog_of(&jar.relative_path),
        jar_name: jar.jar_name.clone(),
        sha256: None,
        old_sha256: Some(jar.sha256.clone()),
        update_time: None,
    }
}

/// 初始化索引（必要时 `--force` 重建）。
pub fn init(context: &LibContext<'_>, force: bool) -> Result<LibInitResult, CosmicError> {
    let started = Instant::now();
    context.validate_lib_dir()?;
    let paths = scan::discover_jars(&context.lib_dir, context.reporter)?;
    if paths.is_empty() {
        context.reporter.warning(
            &Warning::new("JAR_NOT_FOUND", "lib_dir 下没有找到 jar 文件。")
                .with_path(context.lib_dir.display().to_string()),
        );
    }
    let summary = scan::scan_all(
        &context.lib_dir,
        &paths,
        context.threads,
        context.max_nested_jar_depth,
        context.reporter,
    )?;
    if summary.jars.is_empty() && summary.skipped_jars > 0 {
        return Err(
            CosmicError::new("JAR_READ_FAILED", "所有 jar 均无法读取或解析，索引未建立。")
                .with_details(serde_json::json!({
                    "libDir": context.lib_dir.display().to_string(),
                    "skippedJarCount": summary.skipped_jars,
                }))
                .with_hint("检查 libDir 下 jar 文件是否完整、可读。"),
        );
    }
    let winners = scan::dedupe_classes(&summary.jars);
    let mut conn = db::open_new(&context.db_path, force)?;
    let tx = conn.transaction().map_err(tx_error)?;
    for jar in &summary.jars {
        db::insert_jar(&tx, jar)?;
    }
    for (jar, class) in &winners {
        db::upsert_class(
            &tx,
            &class.class_name,
            &class.simple_name,
            &class.package_name,
            &class.class_entry,
            &jar.id,
        )?;
    }
    db::upsert_db_info(
        &tx,
        &context.env_id,
        &context.env_name,
        &context.lib_dir.display().to_string(),
        summary.jars.len() as i64,
        winners.len() as i64,
    )?;
    tx.commit().map_err(tx_error)?;
    let nested_jar_count = summary.jars.iter().filter(|jar| jar.depth > 0).count();
    Ok(LibInitResult {
        db_path: context.db_path.display().to_string(),
        env: context.env_id.clone(),
        root_path: context.lib_dir.display().to_string(),
        jar_count: summary.jars.len(),
        class_count: winners.len(),
        nested_jar_count,
        skipped_jar_count: summary.skipped_jars,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// 增量同步索引；`preview` 为 `true` 时只输出差异不落库。
pub fn sync(context: &LibContext<'_>, preview: bool) -> Result<LibSyncResult, CosmicError> {
    let started = Instant::now();
    context.validate_lib_dir()?;
    let mut conn = db::open_existing(&context.db_path)?;
    let stored = db::load_jars(&conn)?;
    let paths = scan::discover_jars(&context.lib_dir, context.reporter)?;
    let summary = scan::scan_all(
        &context.lib_dir,
        &paths,
        context.threads,
        context.max_nested_jar_depth,
        context.reporter,
    )?;
    if summary.jars.is_empty() && summary.skipped_jars > 0 {
        return Err(
            CosmicError::new("JAR_READ_FAILED", "所有 jar 均无法读取或解析，索引未更新。")
                .with_details(serde_json::json!({
                    "libDir": context.lib_dir.display().to_string(),
                    "skippedJarCount": summary.skipped_jars,
                }))
                .with_hint("检查 libDir 下 jar 文件是否完整、可读。"),
        );
    }
    let stored_by_path: HashMap<&str, &db::StoredJar> = stored
        .iter()
        .map(|jar| (jar.relative_path.as_str(), jar))
        .collect();
    let current_by_path: HashMap<&str, &ScannedJar> = summary
        .jars
        .iter()
        .map(|jar| (jar.relative_path.as_str(), jar))
        .collect();

    let mut added: Vec<&ScannedJar> = Vec::new();
    let mut updated: Vec<(&db::StoredJar, &ScannedJar)> = Vec::new();
    let mut unchanged = 0usize;
    for jar in &summary.jars {
        match stored_by_path.get(jar.relative_path.as_str()) {
            None => added.push(jar),
            Some(old) if old.sha256 != jar.sha256 => updated.push((old, jar)),
            Some(_) => unchanged += 1,
        }
    }
    let mut removed: Vec<&db::StoredJar> = stored
        .iter()
        .filter(|jar| !current_by_path.contains_key(jar.relative_path.as_str()))
        .collect();
    added.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    updated.sort_by(|a, b| a.1.relative_path.cmp(&b.1.relative_path));
    removed.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));

    // 收集受影响 FQCN 与旧行，所有查询在写事务前完成。
    let mut affected: BTreeSet<String> = BTreeSet::new();
    let mut old_names_by_jar: HashMap<String, Vec<String>> = HashMap::new();
    for (old, new) in &updated {
        let names = db::class_names_for_jar(&conn, &old.id)?;
        for class in &new.classes {
            affected.insert(class.class_name.clone());
        }
        affected.extend(names.iter().cloned());
        old_names_by_jar.insert(old.id.clone(), names);
    }
    for old in &removed {
        let names = db::class_names_for_jar(&conn, &old.id)?;
        affected.extend(names.iter().cloned());
        old_names_by_jar.insert(old.id.clone(), names);
    }
    for jar in &added {
        for class in &jar.classes {
            affected.insert(class.class_name.clone());
        }
    }
    let affected_names: Vec<String> = affected.iter().cloned().collect();
    let previous = db::class_rows_for_names(&conn, &affected_names)?;
    let candidates = scan::class_candidates(&summary.jars);
    let mut jar_list: Vec<LibSyncJarChange> = Vec::new();
    jar_list.extend(added.iter().map(|jar| added_change(jar)));
    jar_list.extend(updated.iter().map(|(old, jar)| updated_change(old, jar)));
    jar_list.extend(removed.iter().map(|jar| removed_change(jar)));
    jar_list.sort_by(|a, b| {
        a.catalog
            .cmp(&b.catalog)
            .then_with(|| a.jar_name.cmp(&b.jar_name))
    });

    if preview {
        return Ok(LibSyncResult {
            added: added.len(),
            updated: updated.len(),
            removed: removed.len(),
            unchanged,
            added_jars: added.iter().map(|jar| jar.relative_path.clone()).collect(),
            updated_jars: updated
                .iter()
                .map(|(_, jar)| jar.relative_path.clone())
                .collect(),
            removed_jars: removed
                .iter()
                .map(|jar| jar.relative_path.clone())
                .collect(),
            jar_list,
            class_count: candidates.len() as i64,
            cache_invalidated: 0,
            preview: true,
            skipped_jar_count: summary.skipped_jars,
            duration_ms: started.elapsed().as_millis() as u64,
        });
    }

    let tx = conn.transaction().map_err(tx_error)?;
    let mut cache_invalidated = 0usize;
    let mut deleted_jar_ids: HashSet<String> = HashSet::new();

    for old in &removed {
        if let Some(names) = old_names_by_jar.get(&old.id) {
            db::delete_jar(&tx, &old.id)?;
            deleted_jar_ids.insert(old.id.clone());
            cache_invalidated += db::delete_cache_by_class_names(&tx, names)?;
        } else {
            db::delete_jar(&tx, &old.id)?;
            deleted_jar_ids.insert(old.id.clone());
        }
    }
    for (old, new) in &updated {
        let names = old_names_by_jar.get(&old.id).cloned().unwrap_or_default();
        db::update_jar(&tx, new)?;
        db::delete_classes_for_jar(&tx, &old.id)?;
        deleted_jar_ids.insert(old.id.clone());
        cache_invalidated += db::delete_cache_by_jar_sha(&tx, &old.id, &old.sha256)?;
        cache_invalidated += db::delete_cache_by_class_names(&tx, &names)?;
    }
    for jar in &added {
        db::insert_jar(&tx, jar)?;
    }

    for name in &affected_names {
        let winner = candidates
            .get(name.as_str())
            .and_then(|cands| scan::pick_winner(cands));
        match winner {
            Some((jar, class)) => {
                let prev = previous.get(name);
                if let Some(prev) = prev
                    && prev.jar_id != jar.id
                {
                    cache_invalidated += db::delete_cache_by_class_name(&tx, name)?;
                }
                let needs_upsert = match prev {
                    None => true,
                    Some(prev) => {
                        deleted_jar_ids.contains(&prev.jar_id)
                            || prev.jar_id != jar.id
                            || prev.class_entry.as_deref() != Some(class.class_entry.as_str())
                    }
                };
                if needs_upsert {
                    db::upsert_class(
                        &tx,
                        &class.class_name,
                        &class.simple_name,
                        &class.package_name,
                        &class.class_entry,
                        &jar.id,
                    )?;
                }
            }
            None => {
                if let Some(prev) = previous.get(name) {
                    db::delete_class(&tx, name)?;
                    cache_invalidated += db::delete_cache_by_class_name(&tx, name)?;
                    deleted_jar_ids.insert(prev.jar_id.clone());
                }
            }
        }
    }

    let class_count = db::count_classes(&tx)?;
    db::upsert_db_info(
        &tx,
        &context.env_id,
        &context.env_name,
        &context.lib_dir.display().to_string(),
        summary.jars.len() as i64,
        class_count,
    )?;
    tx.commit().map_err(tx_error)?;

    Ok(LibSyncResult {
        added: added.len(),
        updated: updated.len(),
        removed: removed.len(),
        unchanged,
        added_jars: added.iter().map(|jar| jar.relative_path.clone()).collect(),
        updated_jars: updated
            .iter()
            .map(|(_, jar)| jar.relative_path.clone())
            .collect(),
        removed_jars: removed
            .iter()
            .map(|jar| jar.relative_path.clone())
            .collect(),
        jar_list,
        class_count,
        cache_invalidated,
        preview: false,
        skipped_jar_count: summary.skipped_jars,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}
