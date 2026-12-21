//! `lib find`：按 FQCN 或简单名查询 class 索引。

use std::collections::HashMap;

use cosmic_common::error::CosmicError;

use crate::db;
use crate::source;
use crate::{LibContext, LibFindMatch, LibFindResult};

/// 查找类；`package`/`jar_name` 为可选的精确过滤条件。
pub fn find(
    context: &LibContext<'_>,
    class_name: &str,
    package: Option<&str>,
    jar_name: Option<&str>,
) -> Result<LibFindResult, CosmicError> {
    context.validate_lib_dir()?;
    let conn = db::open_existing(&context.db_path)?;
    let trimmed = class_name.trim();
    if trimmed.is_empty() {
        return Err(CosmicError::new("INVALID_ARGUMENT", "类名不能为空。")
            .with_hint("使用 --class 指定 FQCN 或简单类名。"));
    }
    let package = normalize_filter(package);
    let jar_name_filter = normalize_filter(jar_name);
    let rows = if trimmed.contains('.') {
        db::class_row_by_name(&conn, trimmed)?
            .into_iter()
            .collect::<Vec<_>>()
    } else {
        db::class_rows_by_simple_name(&conn, trimmed)?
    };
    let jars: HashMap<String, db::StoredJar> = db::load_jars(&conn)?
        .into_iter()
        .map(|jar| (jar.id.clone(), jar))
        .collect();
    let mut matches = Vec::new();
    for row in rows {
        if let Some(package) = package
            && row.package_name.as_deref() != Some(package)
        {
            continue;
        }
        let Some(jar) = jars.get(&row.jar_id) else {
            continue;
        };
        if let Some(jar_name) = jar_name_filter
            && jar.jar_name != jar_name
        {
            continue;
        }
        let (status, project_source_path) = source::source_status(&conn, context, &row, jar)?;
        matches.push(LibFindMatch {
            class_name: row.class_name.clone(),
            simple_name: row.simple_name.clone().unwrap_or_default(),
            package_name: row.package_name.clone().unwrap_or_default(),
            jar_id: jar.id.clone(),
            jar_name: jar.jar_name.clone(),
            jar_path: jar.file_path.clone(),
            relative_path: jar.relative_path.clone(),
            jar_sha256: jar.sha256.clone(),
            nested_depth: source::nested_depth(&jar.relative_path),
            class_entry: row.class_entry.clone().unwrap_or_default(),
            source_status: status.to_string(),
            project_source_path,
        });
    }
    if matches.is_empty() {
        let mut details = serde_json::json!({ "className": trimmed });
        if let Some(package) = package {
            details["package"] = serde_json::Value::String(package.to_string());
        }
        if let Some(jar_name) = jar_name_filter {
            details["jarName"] = serde_json::Value::String(jar_name.to_string());
        }
        return Err(
            CosmicError::new("LIB_CLASS_NOT_FOUND", format!("类不在索引：{trimmed}"))
                .with_details(details)
                .with_hint(
                    "运行 `cosmic-dev-helper lib init` 或 `cosmic-dev-helper lib sync` 后重试。",
                ),
        );
    }
    matches.sort_by(|a, b| {
        a.class_name
            .cmp(&b.class_name)
            .then_with(|| a.relative_path.cmp(&b.relative_path))
    });
    let ambiguous = matches.len() > 1;
    Ok(LibFindResult { matches, ambiguous })
}

fn normalize_filter(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}
