//! SQL API 客户端与结果模型。

use std::collections::HashSet;
use std::time::Instant;

use serde::Serialize;
use serde_json::{Value, json};

use cosmic_common::CosmicError;
use cosmic_common::auth::AuthSession;
use cosmic_common::sql_client::SqlApiClient;
use cosmic_common::utils::is_valid_db_route;

/// SQL API 返回的元信息。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SqlApiInfo {
    /// API 错误码（成功为 `"0"`）。
    pub error_code: String,
    /// API 消息。
    pub message: String,
    /// API 状态。
    pub status: bool,
}

/// 预置查询结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SqlPresetResult {
    /// 预置查询类型。
    pub preset_type: String,
    /// 查询关键字。
    pub keyword: String,
    /// 行数。
    pub row_count: usize,
    /// 列并集（按首次出现顺序）。
    pub columns: Vec<String>,
    /// 原始行；单对象结果也归一化为数组。
    pub rows: Vec<Value>,
    /// API 元信息。
    pub api: SqlApiInfo,
    /// 请求耗时（毫秒）。
    pub elapsed_ms: u64,
}

/// 查询结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SqlQueryResult {
    /// 请求路由。
    pub db_route: String,
    /// 原样 SQL。
    pub sql: String,
    /// 行数。
    pub row_count: usize,
    /// 列并集（按首次出现顺序）。
    pub columns: Vec<String>,
    /// 原始行。
    pub rows: Vec<Value>,
    /// API 元信息。
    pub api: SqlApiInfo,
    /// 请求耗时（毫秒）。
    pub elapsed_ms: u64,
}

/// 基于鉴权会话的 SQL API 客户端。
pub struct CosmicSqlClient<'a> {
    auth: &'a AuthSession,
    api_url: String,
}

impl<'a> CosmicSqlClient<'a> {
    /// 由域名与 `sql_api_url` 构造完整地址。
    pub fn new(auth: &'a AuthSession, domain: &str, sql_api_url: &str) -> Self {
        Self {
            auth,
            api_url: format!("{}{}", domain.trim_end_matches('/'), sql_api_url),
        }
    }

    /// 发送自定义 SQL 请求。
    pub fn query(&self, db_route: &str, sql: &str) -> Result<SqlQueryResult, CosmicError> {
        if db_route.trim().is_empty() {
            return Err(CosmicError::new(
                "DB_ROUTE_REQUIRED",
                "未提供 dbRoute；SQL 工具不会自动推断。",
            )
            .with_hint(
                "Run `cosmic-dev-helper metadata form --form <Key>` and use \
                 data.businessObjects[].storage.dbRoute.",
            ));
        }
        if !is_valid_db_route(db_route) {
            return Err(
                CosmicError::new("INVALID_DB_ROUTE", format!("dbRoute 非法：{db_route}"))
                    .with_details(json!({ "dbRoute": db_route })),
            );
        }
        let payload = json!({
            "type": "custom",
            "dbRoute": db_route,
            "sql": sql,
        });
        let started = Instant::now();
        let response = self.auth.post_json(
            &self.api_url,
            &payload,
            &[("Accept", "application/json")],
            "sql",
        )?;
        response.ensure_success("sql")?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let value: Value = serde_json::from_slice(cosmic_common::fsutil::strip_utf8_bom(
            &response.body,
        ))
        .map_err(|_| {
            CosmicError::new("SQL_RESPONSE_INVALID", "SQL API 响应不是合法 JSON")
                .with_details(json!({ "httpStatus": response.status, "endpoint": "sql" }))
        })?;
        build_result(value, db_route, sql, elapsed_ms, response.status)
    }

    /// 发送预置 SQL 请求。
    pub fn preset(&self, preset_type: &str, keyword: &str) -> Result<SqlPresetResult, CosmicError> {
        let preset_type = preset_type.trim();
        let keyword = keyword.trim();
        if preset_type.is_empty() {
            return Err(CosmicError::new(
                "INVALID_ARGUMENT",
                "未提供预置查询类型；请传入 --type。",
            )
            .with_hint("运行 `cosmic-dev-helper sql preset --type <type> --keyword <keyword>`。"));
        }
        if keyword.is_empty() {
            return Err(CosmicError::new(
                "INVALID_ARGUMENT",
                "未提供查询关键字；请传入 --keyword。",
            )
            .with_hint("运行 `cosmic-dev-helper sql preset --type <type> --keyword <keyword>`。"));
        }
        let payload = json!({
            "type": preset_type,
            "keyword": keyword,
        });
        let started = Instant::now();
        let response = self.auth.post_json(
            &self.api_url,
            &payload,
            &[("Accept", "application/json")],
            "sql",
        )?;
        response.ensure_success("sql")?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let value: Value = serde_json::from_slice(cosmic_common::fsutil::strip_utf8_bom(
            &response.body,
        ))
        .map_err(|_| {
            CosmicError::new("SQL_RESPONSE_INVALID", "SQL API 响应不是合法 JSON")
                .with_details(json!({ "httpStatus": response.status, "endpoint": "sql" }))
        })?;
        let (api, rows) = parse_result(value, response.status)?;
        let columns = collect_columns(&rows);
        Ok(SqlPresetResult {
            preset_type: preset_type.to_string(),
            keyword: keyword.to_string(),
            row_count: rows.len(),
            columns,
            rows,
            api,
            elapsed_ms,
        })
    }
}

impl SqlApiClient for CosmicSqlClient<'_> {
    fn query_rows(&self, db_route: &str, sql: &str) -> Result<Vec<Value>, CosmicError> {
        self.query(db_route, sql).map(|result| result.rows)
    }
}

fn build_result(
    value: Value,
    db_route: &str,
    sql: &str,
    elapsed_ms: u64,
    http_status: u16,
) -> Result<SqlQueryResult, CosmicError> {
    let (api, rows) = parse_result(value, http_status)?;
    let columns = collect_columns(&rows);
    Ok(SqlQueryResult {
        db_route: db_route.to_string(),
        sql: sql.to_string(),
        row_count: rows.len(),
        columns,
        rows,
        api,
        elapsed_ms,
    })
}

/// 校验 API 状态并归一化 `data.result`：
/// 数组按原样返回，单对象包装为单行数组。
fn parse_result(value: Value, http_status: u16) -> Result<(SqlApiInfo, Vec<Value>), CosmicError> {
    let status = value
        .get("status")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let error_code = value
        .get("errorCode")
        .map(value_to_string)
        .unwrap_or_default();
    let message = value
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    if !status || error_code != "0" {
        let api_message = if message.trim().is_empty() {
            "SQL API returned an error.".to_string()
        } else {
            message.clone()
        };
        return Err(
            CosmicError::new("SQL_API_ERROR", api_message).with_details(json!({
                "endpoint": "sql",
                "httpStatus": http_status,
                "apiErrorCode": error_code,
                "apiMessage": message,
            })),
        );
    }
    let result_value = value
        .get("data")
        .and_then(Value::as_object)
        .and_then(|data| data.get("result"));
    let rows = match result_value {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(_)) => vec![result_value.cloned().unwrap_or(Value::Null)],
        _ => {
            return Err(
                CosmicError::new("SQL_RESPONSE_INVALID", "SQL API 响应缺少 data.result")
                    .with_details(json!({ "endpoint": "sql", "httpStatus": http_status })),
            );
        }
    };
    Ok((
        SqlApiInfo {
            error_code,
            message,
            status,
        },
        rows,
    ))
}

fn collect_columns(rows: &[Value]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut columns = Vec::new();
    for row in rows {
        let Some(object) = row.as_object() else {
            continue;
        };
        for key in object.keys() {
            if seen.insert(key.clone()) {
                columns.push(key.clone());
            }
        }
    }
    columns
}

fn value_to_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_union_in_first_seen_order() {
        let rows = vec![
            json!({"a": 1, "b": 2}),
            json!({"b": 3, "c": 4}),
            json!("not an object"),
        ];
        assert_eq!(collect_columns(&rows), vec!["a", "b", "c"]);
    }

    #[test]
    fn success_response_is_parsed() {
        let value = json!({
            "data": {"result": [{"fid": "1", "fnumber": "administrator"}]},
            "errorCode": "0",
            "message": "",
            "status": true
        });
        let result = build_result(value, "sys", "SELECT 1", 12, 200).expect("result");
        assert_eq!(result.row_count, 1);
        assert_eq!(result.columns, vec!["fid", "fnumber"]);
        assert_eq!(result.api.error_code, "0");
    }

    #[test]
    fn api_error_maps_to_sql_api_error() {
        let value = json!({
            "data": null,
            "errorCode": "DubboServiceLookup",
            "message": "datacenter not set datasource",
            "status": false
        });
        let err = build_result(value, "meta", "SELECT 1", 5, 200).expect_err("api error");
        assert_eq!(err.code, "SQL_API_ERROR");
        assert_eq!(err.exit_code, 4);
        assert_eq!(
            err.details.expect("details")["apiErrorCode"],
            "DubboServiceLookup"
        );
    }

    #[test]
    fn missing_result_array_is_invalid_response() {
        let value = json!({
            "data": {},
            "errorCode": "0",
            "message": "",
            "status": true
        });
        let err = build_result(value, "sys", "SELECT 1", 5, 200).expect_err("invalid");
        assert_eq!(err.code, "SQL_RESPONSE_INVALID");
        assert_eq!(err.exit_code, 5);
    }

    #[test]
    fn empty_result_is_success() {
        let value = json!({
            "data": {"result": []},
            "errorCode": "0",
            "message": "",
            "status": true
        });
        let result = build_result(value, "sys", "SELECT 1", 1, 200).expect("ok");
        assert_eq!(result.row_count, 0);
        assert!(result.columns.is_empty());
        assert!(result.rows.is_empty());
    }

    #[test]
    fn preset_single_object_is_wrapped_as_row() {
        let value = json!({
            "data": {"result": {"fid": "1", "fnumber": "word_barcode_rule"}},
            "errorCode": "0",
            "message": null,
            "status": true
        });
        let (api, rows) = parse_result(value, 200).expect("preset");
        assert_eq!(api.error_code, "0");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["fnumber"], "word_barcode_rule");
    }

    #[test]
    fn preset_array_is_kept() {
        let value = json!({
            "data": {"result": [
                {"fid": "1", "fnumber": "a"},
                {"fid": "2", "fnumber": "b"}
            ]},
            "errorCode": "0",
            "message": null,
            "status": true
        });
        let (_, rows) = parse_result(value, 200).expect("preset");
        assert_eq!(rows.len(), 2);
        assert_eq!(collect_columns(&rows), vec!["fid", "fnumber"]);
    }
}
