//! 表结构（列清单）查询 SQL 生成：按数据库方言生成只读查询。
//!
//! 模板参考 `docs/references/苍穹API脚本/金蝶云苍穹数据库表结构查询知识库.md`；
//! 表名与 schema 仅允许安全标识符字符，避免拼接注入。

use cosmic_common::CosmicError;
use serde_json::json;

/// 支持的数据库方言。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlDialect {
    /// MySQL / MySQL 兼容（苍穹默认）。
    Mysql,
    /// Oracle。
    Oracle,
    /// PostgreSQL。
    Postgres,
    /// SQL Server。
    SqlServer,
    /// 达梦 DM。
    Dm,
}

impl SqlDialect {
    /// 解析方言名称（不区分大小写，支持常见别名）。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "mysql" | "my-sql" => Some(Self::Mysql),
            "oracle" | "ora" => Some(Self::Oracle),
            "postgres" | "postgresql" | "pg" => Some(Self::Postgres),
            "sqlserver" | "sql-server" | "mssql" => Some(Self::SqlServer),
            "dm" | "dameng" => Some(Self::Dm),
            _ => None,
        }
    }

    /// 方言标准名。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mysql => "mysql",
            Self::Oracle => "oracle",
            Self::Postgres => "postgres",
            Self::SqlServer => "sqlserver",
            Self::Dm => "dm",
        }
    }
}

/// 安全 SQL 标识符：仅字母、数字、下划线、`$`。
pub fn is_safe_identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '$')
}

/// 生成列清单查询 SQL。
pub fn build_columns_query(
    dialect: SqlDialect,
    table: &str,
    schema: Option<&str>,
) -> Result<String, CosmicError> {
    let table = table.trim();
    if !is_safe_identifier(table) {
        return Err(invalid_identifier("table", table));
    }
    let schema = schema.map(str::trim).filter(|value| !value.is_empty());
    if let Some(schema) = schema
        && !is_safe_identifier(schema)
    {
        return Err(invalid_identifier("schema", schema));
    }

    let sql = match dialect {
        SqlDialect::Mysql => {
            let schema_condition = match schema {
                Some(schema) => format!("'{schema}'"),
                None => "DATABASE()".to_string(),
            };
            format!(
                "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_KEY, COLUMN_DEFAULT, \
                 COLUMN_COMMENT \
                 FROM information_schema.COLUMNS \
                 WHERE TABLE_SCHEMA = {schema_condition} AND TABLE_NAME = '{table}' \
                 ORDER BY ORDINAL_POSITION"
            )
        }
        SqlDialect::Oracle | SqlDialect::Dm => {
            let table_upper = table.to_ascii_uppercase();
            match schema {
                Some(schema) => {
                    let schema_upper = schema.to_ascii_uppercase();
                    format!(
                        "SELECT t.COLUMN_ID, t.COLUMN_NAME, t.DATA_TYPE, t.DATA_LENGTH, \
                         t.DATA_PRECISION, t.DATA_SCALE, t.NULLABLE, t.DATA_DEFAULT, c.COMMENTS \
                         FROM all_tab_columns t \
                         LEFT JOIN all_col_comments c ON c.owner = t.owner \
                         AND c.table_name = t.table_name AND c.column_name = t.column_name \
                         WHERE t.owner = '{schema_upper}' AND t.table_name = '{table_upper}' \
                         ORDER BY t.COLUMN_ID"
                    )
                }
                None => format!(
                    "SELECT t.COLUMN_ID, t.COLUMN_NAME, t.DATA_TYPE, t.DATA_LENGTH, \
                     t.DATA_PRECISION, t.DATA_SCALE, t.NULLABLE, t.DATA_DEFAULT, c.COMMENTS \
                     FROM user_tab_columns t \
                     LEFT JOIN user_col_comments c ON c.table_name = t.table_name \
                     AND c.column_name = t.column_name \
                     WHERE t.table_name = '{table_upper}' \
                     ORDER BY t.COLUMN_ID"
                ),
            }
        }
        SqlDialect::Postgres => {
            let table_lower = table.to_ascii_lowercase();
            let schema_condition = match schema {
                Some(schema) => {
                    let schema_lower = schema.to_ascii_lowercase();
                    format!(
                        " AND c.relnamespace = (SELECT oid FROM pg_catalog.pg_namespace \
                         WHERE nspname = '{schema_lower}')"
                    )
                }
                None => String::new(),
            };
            format!(
                "SELECT a.attnum, a.attname AS column_name, t.typname AS data_type, a.attlen, \
                 a.atttypmod, a.attnotnull, b.description AS comment \
                 FROM pg_catalog.pg_class c \
                 JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid \
                 JOIN pg_catalog.pg_type t ON a.atttypid = t.oid \
                 LEFT JOIN pg_catalog.pg_description b ON a.attrelid = b.objoid \
                 AND a.attnum = b.objsubid \
                 WHERE a.attnum > 0 AND NOT a.attisdropped AND c.relname = '{table_lower}'\
                 {schema_condition} \
                 ORDER BY a.attnum"
            )
        }
        SqlDialect::SqlServer => {
            let schema_condition = match schema {
                Some(schema) => format!(" AND TABLE_SCHEMA = '{schema}'"),
                None => String::new(),
            };
            format!(
                "SELECT ORDINAL_POSITION, COLUMN_NAME, DATA_TYPE, CHARACTER_MAXIMUM_LENGTH, \
                 NUMERIC_PRECISION, NUMERIC_SCALE, IS_NULLABLE, COLUMN_DEFAULT \
                 FROM INFORMATION_SCHEMA.COLUMNS \
                 WHERE TABLE_NAME = '{table}'{schema_condition} \
                 ORDER BY ORDINAL_POSITION"
            )
        }
    };
    Ok(sql)
}

fn invalid_identifier(field: &str, value: &str) -> CosmicError {
    CosmicError::new("INVALID_ARGUMENT", format!("{field} 非法：{value}"))
        .with_details(json!({ field: value, "reason": "INVALID_IDENTIFIER" }))
        .with_hint("表名与 schema 只能包含字母、数字、下划线和 $。")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialect_names_and_aliases_parse() {
        assert_eq!(SqlDialect::parse("MySQL"), Some(SqlDialect::Mysql));
        assert_eq!(SqlDialect::parse("postgresql"), Some(SqlDialect::Postgres));
        assert_eq!(SqlDialect::parse("mssql"), Some(SqlDialect::SqlServer));
        assert_eq!(SqlDialect::parse("dameng"), Some(SqlDialect::Dm));
        assert_eq!(SqlDialect::parse("unknown"), None);
        assert_eq!(SqlDialect::SqlServer.as_str(), "sqlserver");
    }

    #[test]
    fn mysql_query_uses_schema_or_database() {
        let with_schema =
            build_columns_query(SqlDialect::Mysql, "t_fcs_riskscreensed", Some("cmhk_tmc"))
                .expect("sql");
        assert!(with_schema.contains("TABLE_SCHEMA = 'cmhk_tmc'"));
        assert!(with_schema.contains("TABLE_NAME = 't_fcs_riskscreensed'"));
        assert!(with_schema.contains("ORDER BY ORDINAL_POSITION"));

        let without_schema = build_columns_query(SqlDialect::Mysql, "t_demo", None).expect("sql");
        assert!(without_schema.contains("TABLE_SCHEMA = DATABASE()"));
    }

    #[test]
    fn oracle_and_dm_uppercase_identifiers() {
        for dialect in [SqlDialect::Oracle, SqlDialect::Dm] {
            let sql = build_columns_query(dialect, "t_demo", None).expect("sql");
            assert!(sql.contains("user_tab_columns"));
            assert!(sql.contains("t.table_name = 'T_DEMO'"));
            let sql = build_columns_query(dialect, "t_demo", Some("cmhk")).expect("sql");
            assert!(sql.contains("all_tab_columns"));
            assert!(sql.contains("t.owner = 'CMHK'"));
        }
    }

    #[test]
    fn postgres_and_sqlserver_queries_support_schema() {
        let pg = build_columns_query(SqlDialect::Postgres, "T_Demo", Some("Public")).expect("sql");
        assert!(pg.contains("c.relname = 't_demo'"));
        assert!(pg.contains("nspname = 'public'"));

        let mssql = build_columns_query(SqlDialect::SqlServer, "t_demo", Some("dbo")).expect("sql");
        assert!(mssql.contains("INFORMATION_SCHEMA.COLUMNS"));
        assert!(mssql.contains("TABLE_SCHEMA = 'dbo'"));
        assert!(mssql.contains("TABLE_NAME = 't_demo'"));
    }

    #[test]
    fn unsafe_identifiers_are_rejected() {
        for bad in [
            "t_demo; DROP TABLE x",
            "t_demo' OR 1=1",
            "schema.table",
            "",
            "表",
        ] {
            let err = build_columns_query(SqlDialect::Mysql, bad, None).expect_err(bad);
            assert_eq!(err.code, "INVALID_ARGUMENT");
            assert_eq!(err.exit_code, 2);
        }
        let err = build_columns_query(SqlDialect::Mysql, "t_demo", Some("bad schema"))
            .expect_err("schema");
        assert_eq!(err.code, "INVALID_ARGUMENT");
        assert!(is_safe_identifier("t_fcs_riskscreensed"));
        assert!(!is_safe_identifier("t.fcs"));
    }
}
