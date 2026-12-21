//! Lib SQLite 库：建库、PRAGMA、DDL 与读写辅助。

use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use cosmic_common::error::CosmicError;
use cosmic_common::utils::now_utc_iso8601;

use crate::scan::ScannedJar;

/// 附录 B 的完整 DDL（列名与 `indexed_dete` 拼写保持不变）。
const DDL: &str = r#"
CREATE TABLE IF NOT EXISTS db_info (
    id             TEXT NOT NULL PRIMARY KEY,
    name           TEXT,
    root_path      TEXT NOT NULL,
    jar_count      INTEGER,
    class_count    INTEGER,
    create_date    DATETIME,
    sync_date      DATETIME
);

CREATE TABLE IF NOT EXISTS jar_resource_info (
    id            TEXT NOT NULL PRIMARY KEY,
    jar_name      TEXT,
    file_path     TEXT,
    relative_path TEXT,
    file_sha256   TEXT,
    indexed_dete  DATETIME
);
CREATE UNIQUE INDEX IF NOT EXISTS ux_jar_relative_path
    ON jar_resource_info(relative_path);
CREATE INDEX IF NOT EXISTS idx_jar_resource_info_jar_name
    ON jar_resource_info(jar_name);
CREATE INDEX IF NOT EXISTS idx_jar_resource_info_file_sha256
    ON jar_resource_info(file_sha256);

CREATE TABLE IF NOT EXISTS class_index (
    id           TEXT NOT NULL PRIMARY KEY,
    class_name   TEXT NOT NULL,
    simple_name  TEXT,
    package_name TEXT,
    class_entry  TEXT,
    jar_id       TEXT NOT NULL,
    updated_date DATETIME,
    FOREIGN KEY (jar_id) REFERENCES jar_resource_info(id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ux_class_name
    ON class_index(class_name);
CREATE INDEX IF NOT EXISTS idx_class_index_simple_name
    ON class_index(simple_name);
CREATE INDEX IF NOT EXISTS idx_class_index_package_name
    ON class_index(package_name);
CREATE INDEX IF NOT EXISTS idx_class_index_jar_id
    ON class_index(jar_id);

CREATE TABLE IF NOT EXISTS class_source_cache (
    id          TEXT NOT NULL PRIMARY KEY,
    class_name  TEXT,
    jar_id      TEXT,
    jar_name    TEXT,
    jar_sha256  TEXT,
    source_code TEXT,
    FOREIGN KEY (jar_id) REFERENCES jar_resource_info(id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ux_source_class_sha
    ON class_source_cache(class_name, jar_sha256);
CREATE INDEX IF NOT EXISTS idx_class_source_cache_jar_id
    ON class_source_cache(jar_id);
CREATE INDEX IF NOT EXISTS idx_class_source_cache_jar_sha256
    ON class_source_cache(jar_sha256);
CREATE INDEX IF NOT EXISTS idx_class_source_cache_class_jar
    ON class_source_cache(class_name, jar_id);

PRAGMA user_version = 1;
"#;

/// jar 行。
#[derive(Debug, Clone)]
pub struct StoredJar {
    /// 主键。
    pub id: String,
    /// jar 文件名。
    pub jar_name: String,
    /// 文件路径（嵌套为 `outer.jar!/inner.jar`）。
    pub file_path: String,
    /// 相对 `lib_dir` 的路径。
    pub relative_path: String,
    /// jar 内容 SHA-256。
    pub sha256: String,
}

/// class_index 行。
#[derive(Debug, Clone)]
pub struct ClassRow {
    /// FQCN。
    pub class_name: String,
    /// 简单名。
    pub simple_name: Option<String>,
    /// 包名。
    pub package_name: Option<String>,
    /// class entry。
    pub class_entry: Option<String>,
    /// 所属 jar id。
    pub jar_id: String,
}

/// class_source_cache 行。
#[derive(Debug, Clone)]
pub struct CacheRow {
    /// 主键。
    pub id: String,
    /// FQCN。
    pub class_name: Option<String>,
    /// 来源 jar id。
    pub jar_id: Option<String>,
    /// 来源 jar 名。
    pub jar_name: Option<String>,
    /// 来源 jar SHA-256。
    pub jar_sha256: Option<String>,
    /// 源码全文。
    pub source_code: Option<String>,
}

fn map_db(context: &str, err: rusqlite::Error) -> CosmicError {
    CosmicError::new("DB_WRITE_FAILED", format!("SQLite {context} 失败：{err}"))
}

fn configure(conn: &Connection) -> Result<(), CosmicError> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000;",
    )
    .map_err(|err| map_db("PRAGMA", err))?;
    let _mode: String = conn
        .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
        .map_err(|err| map_db("journal_mode", err))?;
    Ok(())
}

/// 新建（或 `--force` 重建）数据库并建表。
pub fn open_new(db_path: &Path, force: bool) -> Result<Connection, CosmicError> {
    if db_path.exists() {
        if !force {
            return Err(CosmicError::new(
                "LIB_DB_EXISTS",
                format!("Lib 数据库已存在：{}", db_path.display()),
            )
            .with_details(serde_json::json!({ "dbPath": db_path.display().to_string() }))
            .with_hint("使用 --force 删除并重建（源码缓存会丢失）。"));
        }
        remove_db_files(db_path)?;
    }
    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            CosmicError::new(
                "DB_WRITE_FAILED",
                format!("无法创建 db 目录：{}", parent.display()),
            )
            .with_details(serde_json::json!({
                "path": parent.display().to_string(),
                "ioError": err.to_string(),
            }))
        })?;
    }
    let conn = Connection::open(db_path).map_err(|err| map_db("打开数据库", err))?;
    configure(&conn)?;
    conn.execute_batch(DDL).map_err(|err| map_db("建表", err))?;
    check_user_version(&conn)?;
    Ok(conn)
}

/// 打开已初始化的数据库。
pub fn open_existing(db_path: &Path) -> Result<Connection, CosmicError> {
    if !db_path.exists() {
        return Err(CosmicError::new(
            "LIB_DB_NOT_INITIALIZED",
            format!("Lib 数据库不存在：{}", db_path.display()),
        )
        .with_details(serde_json::json!({ "dbPath": db_path.display().to_string() }))
        .with_hint("先运行 `cosmic-dev-helper lib init`。"));
    }
    let conn = Connection::open(db_path).map_err(|err| map_db("打开数据库", err))?;
    configure(&conn)?;
    check_user_version(&conn)?;
    Ok(conn)
}

fn check_user_version(conn: &Connection) -> Result<(), CosmicError> {
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|err| map_db("读取 user_version", err))?;
    if version != 1 {
        return Err(CosmicError::new(
            "LIB_DB_SCHEMA_MISMATCH",
            format!("Lib 数据库 schema 版本不匹配：{version}（期望 1）"),
        )
        .with_details(serde_json::json!({ "userVersion": version, "expected": 1 }))
        .with_hint("删除 db 目录下对应数据库后重新运行 `cosmic-dev-helper lib init`。"));
    }
    Ok(())
}

fn remove_db_files(db_path: &Path) -> Result<(), CosmicError> {
    let mut targets = vec![db_path.to_path_buf()];
    let mut wal = db_path.as_os_str().to_owned();
    wal.push("-wal");
    targets.push(wal.into());
    let mut shm = db_path.as_os_str().to_owned();
    shm.push("-shm");
    targets.push(shm.into());
    for target in targets {
        match fs::remove_file(&target) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(CosmicError::new(
                    "DB_WRITE_FAILED",
                    format!("无法删除旧数据库：{}", target.display()),
                )
                .with_details(serde_json::json!({
                    "path": target.display().to_string(),
                    "ioError": err.to_string(),
                })));
            }
        }
    }
    Ok(())
}

/// 插入 jar 行。
pub fn insert_jar(tx: &Transaction<'_>, jar: &ScannedJar) -> Result<(), CosmicError> {
    tx.execute(
        "INSERT INTO jar_resource_info (id, jar_name, file_path, relative_path, file_sha256, indexed_dete)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            jar.id,
            jar.jar_name,
            jar.file_path,
            jar.relative_path,
            jar.sha256,
            now_utc_iso8601(),
        ],
    )
    .map_err(|err| map_db("写入 jar_resource_info", err))?;
    Ok(())
}

/// 更新 jar 行（同步时 SHA 变化）。
pub fn update_jar(tx: &Transaction<'_>, jar: &ScannedJar) -> Result<(), CosmicError> {
    tx.execute(
        "UPDATE jar_resource_info
         SET jar_name = ?2, file_path = ?3, file_sha256 = ?4, indexed_dete = ?5
         WHERE id = ?1",
        params![
            jar.id,
            jar.jar_name,
            jar.file_path,
            jar.sha256,
            now_utc_iso8601(),
        ],
    )
    .map_err(|err| map_db("更新 jar_resource_info", err))?;
    Ok(())
}

/// 删除 jar 行（级联删除 class_index 与同 jar 的源码缓存）。
pub fn delete_jar(tx: &Transaction<'_>, jar_id: &str) -> Result<(), CosmicError> {
    tx.execute(
        "DELETE FROM jar_resource_info WHERE id = ?1",
        params![jar_id],
    )
    .map_err(|err| map_db("删除 jar_resource_info", err))?;
    Ok(())
}

/// 插入或更新 class_index 行。
pub fn upsert_class(
    tx: &Transaction<'_>,
    class_name: &str,
    simple_name: &str,
    package_name: &str,
    class_entry: &str,
    jar_id: &str,
) -> Result<(), CosmicError> {
    let id = cosmic_common::utils::sha256_hex(class_name.as_bytes());
    tx.execute(
        "INSERT INTO class_index (id, class_name, simple_name, package_name, class_entry, jar_id, updated_date)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(class_name) DO UPDATE SET
             simple_name = excluded.simple_name,
             package_name = excluded.package_name,
             class_entry = excluded.class_entry,
             jar_id = excluded.jar_id,
             updated_date = excluded.updated_date",
        params![
            id,
            class_name,
            simple_name,
            package_name,
            class_entry,
            jar_id,
            now_utc_iso8601(),
        ],
    )
    .map_err(|err| map_db("写入 class_index", err))?;
    Ok(())
}

/// 删除单个 class_index 行。
pub fn delete_class(tx: &Transaction<'_>, class_name: &str) -> Result<(), CosmicError> {
    tx.execute(
        "DELETE FROM class_index WHERE class_name = ?1",
        params![class_name],
    )
    .map_err(|err| map_db("删除 class_index", err))?;
    Ok(())
}

/// 删除某个 jar 的全部 class_index 行。
pub fn delete_classes_for_jar(tx: &Transaction<'_>, jar_id: &str) -> Result<usize, CosmicError> {
    tx.execute("DELETE FROM class_index WHERE jar_id = ?1", params![jar_id])
        .map_err(|err| map_db("删除 class_index", err))
}

/// 读取全部 jar 行。
pub fn load_jars(conn: &Connection) -> Result<Vec<StoredJar>, CosmicError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, jar_name, file_path, relative_path, file_sha256
             FROM jar_resource_info ORDER BY relative_path",
        )
        .map_err(|err| map_db("读取 jar_resource_info", err))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(StoredJar {
                id: row.get(0)?,
                jar_name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                file_path: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                relative_path: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                sha256: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            })
        })
        .map_err(|err| map_db("读取 jar_resource_info", err))?;
    let mut jars = Vec::new();
    for row in rows {
        jars.push(row.map_err(|err| map_db("读取 jar_resource_info", err))?);
    }
    Ok(jars)
}

/// 读取单个 jar。
pub fn jar_by_id(conn: &Connection, jar_id: &str) -> Result<Option<StoredJar>, CosmicError> {
    conn.query_row(
        "SELECT id, jar_name, file_path, relative_path, file_sha256
         FROM jar_resource_info WHERE id = ?1",
        params![jar_id],
        |row| {
            Ok(StoredJar {
                id: row.get(0)?,
                jar_name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                file_path: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                relative_path: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                sha256: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            })
        },
    )
    .optional()
    .map_err(|err| map_db("读取 jar_resource_info", err))
}

/// 某个 jar 当前索引的全部类名。
pub fn class_names_for_jar(conn: &Connection, jar_id: &str) -> Result<Vec<String>, CosmicError> {
    let mut stmt = conn
        .prepare("SELECT class_name FROM class_index WHERE jar_id = ?1 ORDER BY class_name")
        .map_err(|err| map_db("读取 class_index", err))?;
    let rows = stmt
        .query_map(params![jar_id], |row| row.get::<_, String>(0))
        .map_err(|err| map_db("读取 class_index", err))?;
    let mut names = Vec::new();
    for row in rows {
        names.push(row.map_err(|err| map_db("读取 class_index", err))?);
    }
    Ok(names)
}

/// 按类名读取 class_index 行。
pub fn class_row_by_name(
    conn: &Connection,
    class_name: &str,
) -> Result<Option<ClassRow>, CosmicError> {
    conn.query_row(
        "SELECT class_name, simple_name, package_name, class_entry, jar_id
         FROM class_index WHERE class_name = ?1",
        params![class_name],
        |row| {
            Ok(ClassRow {
                class_name: row.get(0)?,
                simple_name: row.get(1)?,
                package_name: row.get(2)?,
                class_entry: row.get(3)?,
                jar_id: row.get(4)?,
            })
        },
    )
    .optional()
    .map_err(|err| map_db("读取 class_index", err))
}

/// 按简单名读取全部 class_index 行。
pub fn class_rows_by_simple_name(
    conn: &Connection,
    simple_name: &str,
) -> Result<Vec<ClassRow>, CosmicError> {
    let mut stmt = conn
        .prepare(
            "SELECT class_name, simple_name, package_name, class_entry, jar_id
             FROM class_index WHERE simple_name = ?1 ORDER BY class_name",
        )
        .map_err(|err| map_db("读取 class_index", err))?;
    let rows = stmt
        .query_map(params![simple_name], |row| {
            Ok(ClassRow {
                class_name: row.get(0)?,
                simple_name: row.get(1)?,
                package_name: row.get(2)?,
                class_entry: row.get(3)?,
                jar_id: row.get(4)?,
            })
        })
        .map_err(|err| map_db("读取 class_index", err))?;
    let mut result = Vec::new();
    for row in rows {
        result.push(row.map_err(|err| map_db("读取 class_index", err))?);
    }
    Ok(result)
}

/// 批量读取多个类名的 class_index 行。
pub fn class_rows_for_names(
    conn: &Connection,
    names: &[String],
) -> Result<std::collections::HashMap<String, ClassRow>, CosmicError> {
    let mut result = std::collections::HashMap::new();
    for chunk in names.chunks(400) {
        if chunk.is_empty() {
            continue;
        }
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!(
            "SELECT class_name, simple_name, package_name, class_entry, jar_id
             FROM class_index WHERE class_name IN ({placeholders})"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|err| map_db("读取 class_index", err))?;
        let params: Vec<&dyn rusqlite::ToSql> = chunk
            .iter()
            .map(|name| name as &dyn rusqlite::ToSql)
            .collect();
        let rows = stmt
            .query_map(params.as_slice(), |row| {
                Ok(ClassRow {
                    class_name: row.get(0)?,
                    simple_name: row.get(1)?,
                    package_name: row.get(2)?,
                    class_entry: row.get(3)?,
                    jar_id: row.get(4)?,
                })
            })
            .map_err(|err| map_db("读取 class_index", err))?;
        for row in rows {
            let row = row.map_err(|err| map_db("读取 class_index", err))?;
            result.insert(row.class_name.clone(), row);
        }
    }
    Ok(result)
}

/// 读取类的源码缓存行（含源码）。
pub fn cache_rows_for_class(
    conn: &Connection,
    class_name: &str,
) -> Result<Vec<CacheRow>, CosmicError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, class_name, jar_id, jar_name, jar_sha256, source_code
             FROM class_source_cache WHERE class_name = ?1",
        )
        .map_err(|err| map_db("读取 class_source_cache", err))?;
    let rows = stmt
        .query_map(params![class_name], |row| {
            Ok(CacheRow {
                id: row.get(0)?,
                class_name: row.get(1)?,
                jar_id: row.get(2)?,
                jar_name: row.get(3)?,
                jar_sha256: row.get(4)?,
                source_code: row.get(5)?,
            })
        })
        .map_err(|err| map_db("读取 class_source_cache", err))?;
    let mut result = Vec::new();
    for row in rows {
        result.push(row.map_err(|err| map_db("读取 class_source_cache", err))?);
    }
    Ok(result)
}

/// 写入源码缓存。
#[allow(clippy::too_many_arguments)]
pub fn upsert_cache(
    tx: &Transaction<'_>,
    class_name: &str,
    jar_id: &str,
    jar_name: &str,
    jar_sha256: &str,
    source_code: &str,
) -> Result<(), CosmicError> {
    let id = cosmic_common::utils::sha256_hex(format!("{class_name}\n{jar_sha256}").as_bytes());
    tx.execute(
        "INSERT INTO class_source_cache (id, class_name, jar_id, jar_name, jar_sha256, source_code)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET
             jar_name = excluded.jar_name,
             source_code = excluded.source_code",
        params![id, class_name, jar_id, jar_name, jar_sha256, source_code],
    )
    .map_err(|err| map_db("写入 class_source_cache", err))?;
    Ok(())
}

/// 删除某来源 jar 旧 SHA 的缓存。
pub fn delete_cache_by_jar_sha(
    tx: &Transaction<'_>,
    jar_id: &str,
    old_sha: &str,
) -> Result<usize, CosmicError> {
    tx.execute(
        "DELETE FROM class_source_cache WHERE jar_id = ?1 AND jar_sha256 = ?2",
        params![jar_id, old_sha],
    )
    .map_err(|err| map_db("删除 class_source_cache", err))
}

/// 按类名删除全部来源缓存。
pub fn delete_cache_by_class_names(
    tx: &Transaction<'_>,
    names: &[String],
) -> Result<usize, CosmicError> {
    let mut total = 0;
    for chunk in names.chunks(400) {
        if chunk.is_empty() {
            continue;
        }
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!("DELETE FROM class_source_cache WHERE class_name IN ({placeholders})");
        let params: Vec<&dyn rusqlite::ToSql> = chunk
            .iter()
            .map(|name| name as &dyn rusqlite::ToSql)
            .collect();
        total += tx
            .execute(&sql, params.as_slice())
            .map_err(|err| map_db("删除 class_source_cache", err))?;
    }
    Ok(total)
}

/// 删除单个类名的全部来源缓存。
pub fn delete_cache_by_class_name(
    tx: &Transaction<'_>,
    class_name: &str,
) -> Result<usize, CosmicError> {
    tx.execute(
        "DELETE FROM class_source_cache WHERE class_name = ?1",
        params![class_name],
    )
    .map_err(|err| map_db("删除 class_source_cache", err))
}

/// class_index 行数。
pub fn count_classes(conn: &Connection) -> Result<i64, CosmicError> {
    conn.query_row("SELECT COUNT(*) FROM class_index", [], |row| row.get(0))
        .map_err(|err| map_db("统计 class_index", err))
}

/// 写入/更新 db_info。
pub fn upsert_db_info(
    tx: &Transaction<'_>,
    id: &str,
    name: &str,
    root_path: &str,
    jar_count: i64,
    class_count: i64,
) -> Result<(), CosmicError> {
    let now = now_utc_iso8601();
    tx.execute(
        "INSERT INTO db_info (id, name, root_path, jar_count, class_count, create_date, sync_date)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT(id) DO UPDATE SET
             name = excluded.name,
             root_path = excluded.root_path,
             jar_count = excluded.jar_count,
             class_count = excluded.class_count,
             sync_date = excluded.sync_date",
        params![id, name, root_path, jar_count, class_count, now],
    )
    .map_err(|err| map_db("写入 db_info", err))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_schema_and_rejects_wrong_version() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let path = dir.path().join("t_lib.db");
        let conn = open_new(&path, false).expect("create");
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("version");
        assert_eq!(version, 1);
        conn.execute_batch("PRAGMA user_version = 2;")
            .expect("bump");
        drop(conn);
        let err = open_existing(&path).expect_err("mismatch");
        assert_eq!(err.code, "LIB_DB_SCHEMA_MISMATCH");
    }

    #[test]
    fn existing_db_requires_force() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let path = dir.path().join("t_lib.db");
        drop(open_new(&path, false).expect("create"));
        let err = open_new(&path, false).expect_err("exists");
        assert_eq!(err.code, "LIB_DB_EXISTS");
        let conn = open_new(&path, true).expect("force");
        drop(conn);
    }

    #[test]
    fn missing_db_reports_not_initialized() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let err = open_existing(&dir.path().join("none.db")).expect_err("missing");
        assert_eq!(err.code, "LIB_DB_NOT_INITIALIZED");
    }
}
