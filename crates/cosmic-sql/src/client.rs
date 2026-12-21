//! SQL API 客户端与结果模型。

use std::collections::HashSet;
use std::time::Instant;

use serde::Serialize;
use serde_json::{Value, json};

use cosmic_common::CosmicError;
use cosmic_common::auth::AuthSession;
use cosmic_common::error::truncate_chars;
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
        return Err(classify_api_error(&error_code, &message, http_status));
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

const API_MESSAGE_SUMMARY_CHARS: usize = 300;
const API_MESSAGE_EXCERPT_CHARS: usize = 500;

/// 将服务端 API 错误细分为瞬时故障、语义错误与守卫拒绝，并压缩堆栈输出。
fn classify_api_error(error_code: &str, raw_message: &str, http_status: u16) -> CosmicError {
    let summary = summarize_api_message(raw_message);
    let excerpt = truncate_chars(raw_message, API_MESSAGE_EXCERPT_CHARS);
    let mut details = json!({
        "endpoint": "sql",
        "httpStatus": http_status,
        "apiErrorCode": error_code,
        "apiMessage": excerpt,
    });
    if raw_message.chars().count() > API_MESSAGE_EXCERPT_CHARS {
        details["apiMessageTruncated"] = Value::Bool(true);
    }
    let message = if summary.is_empty() {
        "SQL API returned an error.".to_string()
    } else {
        summary
    };
    let code_lower = error_code.to_ascii_lowercase();
    let raw_lower = raw_message.to_ascii_lowercase();

    if is_transient_unavailable(&code_lower, &raw_lower) {
        details["errorClass"] = Value::String("TRANSIENT".into());
        details["retryable"] = Value::Bool(true);
        return CosmicError::new("SQL_API_UNAVAILABLE", message)
            .with_details(details)
            .with_hint(
                "服务端瞬时不可用（如 Dubbo 路由异常）；只读查询默认自动重试一次，可用 --retry 调整。",
            );
    }
    if raw_lower.contains("datacenter not set datasource") {
        details["errorClass"] = Value::String("ROUTE_UNAVAILABLE".into());
        return CosmicError::new("SQL_API_ERROR", message)
            .with_details(details)
            .with_hint(
                "dbRoute 未配置可用数据源；检查 dbRoute（如 sys / sys.meta）是否正确且在当前环境可用。",
            );
    }
    if raw_lower.contains("ksql disable")
        || (raw_lower.contains("ksql") && raw_lower.contains("disable"))
    {
        details["errorClass"] = Value::String("SERVER_GUARD".into());
        details["origin"] = Value::String("server".into());
        return CosmicError::new("SQL_REJECTED", message)
            .with_details(details)
            .with_hint(
                "服务端 KSQL 限制器拒绝该语句（如 SELECT *）；请显式列出列名，可用 \
                 `sql columns --table <表名> --db-route <route>` 获取列清单。",
            );
    }
    if is_object_not_found(&raw_lower) {
        let (reason, object) = missing_object(raw_message);
        details["errorClass"] = Value::String("EXECUTION".into());
        details["reason"] = Value::String(reason.into());
        if let Some(object) = object {
            details["objectName"] = Value::String(object);
        }
        return CosmicError::new("SQL_EXECUTION_FAILED", message)
            .with_details(details)
            .with_hint(
                "检查表名、列名与 dbRoute 是否正确；可用 \
                 `sql columns --table <表名> --db-route <route>` 核对列清单。",
            );
    }
    if is_permission_denied(&raw_lower) {
        details["errorClass"] = Value::String("PERMISSION".into());
        return CosmicError::new("SQL_PERMISSION_DENIED", message)
            .with_details(details)
            .with_hint("当前登录用户或应用缺少该表/操作的数据库权限；检查数据库账号权限。");
    }
    if is_syntax_error(&raw_lower) {
        details["errorClass"] = Value::String("EXECUTION".into());
        details["reason"] = Value::String("SYNTAX_ERROR".into());
        return CosmicError::new("SQL_EXECUTION_FAILED", message)
            .with_details(details)
            .with_hint(
                "检查 SQL 语法与字段名；可用 `sql columns --table <表名> --db-route <route>` 核对列名。",
            );
    }
    details["errorClass"] = Value::String("API_ERROR".into());
    CosmicError::new("SQL_API_ERROR", message).with_details(details)
}

fn is_transient_unavailable(code_lower: &str, raw_lower: &str) -> bool {
    const MARKERS: [&str; 8] = [
        "服务不可用",
        "invoker列表",
        "no provider",
        "service unavailable",
        "connect timed out",
        "read timed out",
        "connection refused",
        "connection reset",
    ];
    if MARKERS.iter().any(|marker| raw_lower.contains(marker)) {
        return true;
    }
    code_lower.contains("dubbo")
        && (raw_lower.contains("timeout")
            || raw_lower.contains("timed out")
            || raw_lower.contains("unavailable"))
}

fn is_object_not_found(raw_lower: &str) -> bool {
    const TABLE_MARKERS: [&str; 7] = [
        "doesn't exist",
        "does not exist",
        "no such table",
        "unknown table",
        "invalid object name",
        "ora-00942",
        "表或视图不存在",
    ];
    const COLUMN_MARKERS: [&str; 5] = [
        "unknown column",
        "no such column",
        "invalid column name",
        "ora-00904",
        "字段不存在",
    ];
    TABLE_MARKERS
        .iter()
        .chain(COLUMN_MARKERS.iter())
        .any(|marker| raw_lower.contains(marker))
}

fn missing_object(raw_message: &str) -> (&'static str, Option<String>) {
    let lower = raw_message.to_ascii_lowercase();
    if [
        "unknown column",
        "no such column",
        "invalid column name",
        "ora-00904",
        "字段不存在",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return (
            "COLUMN_NOT_FOUND",
            extract_quoted_identifier(raw_message, &["unknown column", "column"]),
        );
    }
    (
        "OBJECT_NOT_FOUND",
        extract_quoted_identifier(raw_message, &["table"]),
    )
}

fn extract_quoted_identifier(raw: &str, prefixes: &[&str]) -> Option<String> {
    let lower = raw.to_ascii_lowercase();
    for prefix in prefixes {
        if let Some(pos) = lower.find(prefix) {
            let rest = raw[pos + prefix.len()..].trim_start();
            let quote = match rest.chars().next() {
                Some(ch @ ('\'' | '"' | '`')) => ch,
                _ => continue,
            };
            let rest = &rest[quote.len_utf8()..];
            if let Some(end) = rest.find(quote) {
                let name = rest[..end].trim();
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
        }
    }
    None
}

fn is_permission_denied(raw_lower: &str) -> bool {
    const MARKERS: [&str; 9] = [
        "permission denied",
        "access denied",
        "command denied",
        "no privileges",
        "insufficient privilege",
        "not authorized",
        "ora-01031",
        "权限不足",
        "无权限",
    ];
    MARKERS.iter().any(|marker| raw_lower.contains(marker))
}

fn is_syntax_error(raw_lower: &str) -> bool {
    const MARKERS: [&str; 7] = [
        "syntax error",
        "sql syntax",
        "incorrect syntax",
        "unexpected token",
        "parse error",
        "ora-00933",
        "ora-00936",
    ];
    MARKERS.iter().any(|marker| raw_lower.contains(marker))
}

/// 错误信封只保留首行摘要与 TraceId，完整堆栈不进入 stdout。
fn summarize_api_message(raw: &str) -> String {
    let first = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let mut summary = truncate_chars(first, API_MESSAGE_SUMMARY_CHARS);
    if let Some(trace_id) = extract_trace_id(raw)
        && !summary.contains(&trace_id)
    {
        summary.push_str(&format!(" (TraceId={trace_id})"));
    }
    summary
}

fn extract_trace_id(raw: &str) -> Option<String> {
    let lower = raw.to_ascii_lowercase();
    let index = lower.find("traceid")?;
    let rest = &raw[index + "traceid".len()..];
    let rest = rest.trim_start_matches(|ch: char| {
        matches!(ch, ' ' | '\t' | ':' | '=' | '"' | '\'' | '(' | '[' | '{')
    });
    let trace: String = rest
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        .collect();
    let trimmed = trace.trim_matches('.');
    (trimmed.len() >= 6).then(|| trimmed.to_string())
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

    fn api_error(error_code: &str, message: &str) -> CosmicError {
        let value = json!({
            "data": null,
            "errorCode": error_code,
            "message": message,
            "status": false
        });
        build_result(value, "tmc", "SELECT 1", 5, 200).expect_err("api error")
    }

    #[test]
    fn transient_dubbo_error_is_retryable_unavailable() {
        let err = api_error(
            "DubboServiceLookup",
            "服务不可用, invoker列表为:[null]\n\tat com.alibaba.dubbo.rpc.protocol.AbstractInvoker.invoke(...)",
        );
        assert_eq!(err.code, "SQL_API_UNAVAILABLE");
        assert_eq!(err.exit_code, 4);
        assert!(err.is_retryable());
        assert_eq!(err.message, "服务不可用, invoker列表为:[null]");
        let details = err.details.expect("details");
        assert_eq!(details["errorClass"], "TRANSIENT");
        assert_eq!(details["retryable"], Value::Bool(true));
    }

    #[test]
    fn datasource_route_error_is_not_retryable() {
        let err = api_error(
            "DubboServiceLookup",
            "datacenter not set datasource: tenantId=demo routeKey=meta",
        );
        assert_eq!(err.code, "SQL_API_ERROR");
        assert!(!err.is_retryable());
        let details = err.details.expect("details");
        assert_eq!(details["errorClass"], "ROUTE_UNAVAILABLE");
    }

    #[test]
    fn missing_table_maps_to_execution_failed_with_object_name() {
        let err = api_error(
            "SomeSqlError",
            "java.sql.SQLSyntaxErrorException: Table 'cmhk_tmc.t_fcs_riscreensed' doesn't exist\n\tat com.mysql.jdbc.SQLError.createSQLException(SQLError.java:691)",
        );
        assert_eq!(err.code, "SQL_EXECUTION_FAILED");
        assert_eq!(err.exit_code, 4);
        assert!(!err.is_retryable());
        let details = err.details.expect("details");
        assert_eq!(details["reason"], "OBJECT_NOT_FOUND");
        assert_eq!(details["objectName"], "cmhk_tmc.t_fcs_riscreensed");
    }

    #[test]
    fn missing_column_maps_to_execution_failed() {
        let err = api_error("ERR", "Unknown column 'fnotexist' in 'field list'");
        assert_eq!(err.code, "SQL_EXECUTION_FAILED");
        let details = err.details.expect("details");
        assert_eq!(details["reason"], "COLUMN_NOT_FOUND");
        assert_eq!(details["objectName"], "fnotexist");
    }

    #[test]
    fn permission_error_has_dedicated_code() {
        let err = api_error(
            "ERR",
            "SELECT command denied to user 'cmhk'@'%' for table 't_demo'",
        );
        assert_eq!(err.code, "SQL_PERMISSION_DENIED");
        assert_eq!(err.exit_code, 4);
    }

    #[test]
    fn ksql_guard_rejection_maps_to_sql_rejected() {
        let err = api_error("KSQL_ERROR", "ksql disable select *");
        assert_eq!(err.code, "SQL_REJECTED");
        assert_eq!(err.exit_code, 7);
        let details = err.details.expect("details");
        assert_eq!(details["errorClass"], "SERVER_GUARD");
        assert_eq!(details["origin"], "server");
    }

    #[test]
    fn syntax_error_maps_to_execution_failed() {
        let err = api_error(
            "ERR",
            "You have an error in your SQL syntax; check the manual near 'FORM t'",
        );
        assert_eq!(err.code, "SQL_EXECUTION_FAILED");
        let details = err.details.expect("details");
        assert_eq!(details["reason"], "SYNTAX_ERROR");
    }

    #[test]
    fn stack_message_keeps_first_line_and_trace_id() {
        let mut raw = String::from("SQL execution failed: duplicate key value\n");
        for index in 0..120 {
            raw.push_str(&format!(
                "\tat com.example.Stack.frame{index}(Stack.java:1)\n"
            ));
        }
        raw.push_str("TraceId: 3f2a9c7b1d4e4a6f\n");
        let err = api_error("ERR", &raw);
        assert_eq!(
            err.message,
            "SQL execution failed: duplicate key value (TraceId=3f2a9c7b1d4e4a6f)"
        );
        let details = err.details.expect("details");
        let excerpt = details["apiMessage"].as_str().expect("apiMessage");
        assert!(excerpt.chars().count() <= API_MESSAGE_EXCERPT_CHARS + 1);
        assert_eq!(details["apiMessageTruncated"], Value::Bool(true));
    }
}
