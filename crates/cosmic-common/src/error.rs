//! 统一错误模型。
//!
//! 所有可预期错误都通过 [`CosmicError`] 表达；错误码稳定、英文、大写下划线，
//! 并映射到固定的退出码。错误详情不得包含 token、Cookie、密钥或完整结果行。

use serde::Serialize;
use serde_json::{Value, json};
use thiserror::Error;

/// 统一的工具错误。
#[derive(Debug, Clone, Error)]
#[error("{message}")]
pub struct CosmicError {
    /// 稳定错误码，例如 `CONFIG_INVALID_JSON`。
    pub code: String,
    /// 面向人的错误信息。
    pub message: String,
    /// 结构化详情；不得包含敏感信息。
    pub details: Option<Value>,
    /// 可操作建议。
    pub hint: Option<String>,
    /// 进程退出码。
    pub exit_code: i32,
    /// 失败时实际使用的环境 id（写入 execution.env）。
    pub execution_env: Option<String>,
}

impl CosmicError {
    /// 创建错误并根据错误码推导退出码。
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        let code = code.into();
        let exit_code = exit_code_for(&code);
        Self {
            code,
            message: message.into(),
            details: None,
            hint: None,
            exit_code,
            execution_env: None,
        }
    }

    /// 记录失败时的执行环境 id。
    pub fn with_execution_env(mut self, env_id: impl Into<String>) -> Self {
        self.execution_env = Some(env_id.into());
        self
    }

    /// 附加结构化详情。
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// 附加可操作建议。
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// 覆盖退出码。
    pub fn with_exit_code(mut self, exit_code: i32) -> Self {
        self.exit_code = exit_code;
        self
    }

    /// 构造内部错误。
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("INTERNAL_ERROR", message)
    }

    /// `details.retryable == true` 时返回 true，供只读调用重试判断。
    pub fn is_retryable(&self) -> bool {
        self.details
            .as_ref()
            .and_then(|details| details.get("retryable"))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    /// 根据 HTTP 状态码构造错误。
    pub fn from_http_status(status: u16, endpoint: &str, body_excerpt: &str) -> Self {
        let (code, message) = match status {
            400 => ("HTTP_BAD_REQUEST", "HTTP 400: request rejected by server."),
            403 => ("HTTP_FORBIDDEN", "HTTP 403: permission denied."),
            404 => ("HTTP_NOT_FOUND", "HTTP 404: endpoint not found."),
            429 => ("HTTP_RATE_LIMITED", "HTTP 429: rate limited."),
            500..=599 => ("HTTP_SERVER_ERROR", "HTTP 5xx: server error."),
            401 => ("AUTH_UNAUTHORIZED", "HTTP 401: unauthorized."),
            300..=399 => ("AUTH_SESSION_EXPIRED", "HTTP redirect: session expired."),
            _ => ("HTTP_CLIENT_ERROR", "Unexpected HTTP status."),
        };
        let mut details = json!({
            "httpStatus": status,
            "endpoint": endpoint,
        });
        if !body_excerpt.is_empty() {
            details["bodyExcerpt"] = Value::String(body_excerpt.to_string());
        }
        if matches!(status, 429 | 500..=599) {
            details["retryable"] = Value::Bool(true);
        }
        Self::new(
            code,
            format!("{message} (status={status}, endpoint={endpoint})"),
        )
        .with_details(details)
    }

    /// 将 reqwest 错误转换为统一网络错误。
    pub fn from_reqwest(err: &reqwest::Error, endpoint: &str) -> Self {
        let (code, message) = if err.is_timeout() {
            ("HTTP_TIMEOUT", "HTTP request timed out.")
        } else if err.is_connect() {
            ("HTTP_NETWORK_ERROR", "Failed to connect to the server.")
        } else if err.is_request() {
            ("HTTP_NETWORK_ERROR", "HTTP request failed.")
        } else {
            ("HTTP_NETWORK_ERROR", "Network error.")
        };
        Self::new(code, format!("{message} endpoint={endpoint}"))
            .with_details(json!({ "endpoint": endpoint, "retryable": true }))
            .with_hint("Check network, proxy and the configured domain, then retry.")
    }

    /// 构造“部分成功”标记错误（结果仍然有效，退出码 8）。
    pub fn partial_success(message: impl Into<String>) -> Self {
        Self::new("PARTIAL_SUCCESS", message)
    }

    /// 便于序列化到输出信封的错误视图。
    ///
    /// `details` 无内容时输出空对象，`hint` 缺省输出空字符串，保证字段始终存在。
    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "message": self.message,
            "details": self.details.clone().unwrap_or_else(|| json!({})),
            "hint": self.hint.clone().unwrap_or_default(),
        })
    }
}

/// 根据错误码返回稳定退出码。
pub fn exit_code_for(code: &str) -> i32 {
    match code {
        // 参数/配置格式错误
        "CONFIG_INVALID_JSON"
        | "CONFIG_MISSING_FIELD"
        | "CONFIG_INVALID_ENV_ID"
        | "CONFIG_INVALID_TENANT"
        | "CONFIG_INVALID_ACCOUNT"
        | "CONFIG_INVALID_DOMAIN"
        | "CONFIG_INVALID_SQL_URL"
        | "CONFIG_INVALID_TOKEN_TTL"
        | "CONFIG_INVALID_THREADS"
        | "CONFIG_INVALID_TIMEOUT"
        | "CONFIG_INVALID_NESTED_DEPTH"
        | "CONFIG_DUPLICATE_ID"
        | "INVALID_METADATA_KEY"
        | "SQL_EMPTY"
        | "SQL_INPUT_CONFLICT"
        | "SQL_INPUT_REQUIRED"
        | "SQL_FILE_READ_FAILED"
        | "DB_ROUTE_REQUIRED"
        | "INVALID_DB_ROUTE"
        | "INVALID_ARGUMENT"
        | "COMMAND_NOT_IMPLEMENTED"
        | "FORMAT_CONFLICT" => 2,
        // 配置缺失 / 环境 / 鉴权配置 / 本地资源初始化
        "CONFIG_NOT_FOUND"
        | "TENANTID_REQUIRED"
        | "ENV_NOT_FOUND"
        | "ENV_EMPTY"
        | "ENV_NOT_SELECTED"
        | "WORKSPACE_NOT_BOUND"
        | "WORKSPACE_AMBIGUOUS"
        | "WORKSPACE_NOT_FOUND"
        | "CONFIG_WRITE_FAILED"
        | "AUTH_APP_TOKEN_FAILED"
        | "AUTH_LOGIN_FAILED"
        | "AUTH_SESSION_EXPIRED"
        | "AUTH_UNAUTHORIZED"
        | "AUTH_FORBIDDEN"
        | "AUTH_INVALID_COOKIE"
        | "SQL_API_URL_MISSING"
        | "LIB_DIR_MISSING"
        | "LIB_DB_EXISTS"
        | "LIB_DB_NOT_INITIALIZED"
        | "LIB_DB_SCHEMA_MISMATCH"
        | "DECOMPILER_UNAVAILABLE" => 3,
        // 网络 / HTTP / API 业务
        "HTTP_TIMEOUT"
        | "HTTP_NETWORK_ERROR"
        | "HTTP_SERVER_ERROR"
        | "HTTP_RATE_LIMITED"
        | "HTTP_BAD_REQUEST"
        | "HTTP_FORBIDDEN"
        | "HTTP_NOT_FOUND"
        | "HTTP_CLIENT_ERROR"
        | "METADATA_API_ERROR"
        | "SQL_API_ERROR"
        | "SQL_API_UNAVAILABLE"
        | "SQL_EXECUTION_FAILED"
        | "SQL_PERMISSION_DENIED" => 4,
        // 响应 / 文件 / 数据库解析
        "RESPONSE_INVALID_XML"
        | "RESPONSE_INVALID_JSON"
        | "LOCAL_FILE_READ_FAILED"
        | "AMBIGUOUS_LOCAL_METADATA"
        | "UNSUPPORTED_METADATA_ROOT"
        | "APP_METADATA_UNSUPPORTED"
        | "PRINT_METADATA_UNSUPPORTED"
        | "LANGUAGE_METADATA_UNSUPPORTED"
        | "OUTPUT_WRITE_FAILED"
        | "SQL_RESPONSE_INVALID"
        | "JAR_READ_FAILED"
        | "DECOMPILE_FAILED"
        | "DB_WRITE_FAILED" => 5,
        // 资源不存在
        "METADATA_NOT_FOUND"
        | "LOCAL_METADATA_NOT_FOUND"
        | "CLASS_NOT_FOUND"
        | "LIB_CLASS_NOT_FOUND"
        | "LIB_CLASS_AMBIGUOUS"
        | "LIB_SOURCE_NOT_FOUND"
        | "JAR_NOT_FOUND"
        | "JAR_AMBIGUOUS"
        | "SOURCE_NOT_FOUND" => 6,
        // 安全守卫
        "SQL_REJECTED" | "SQL_PLACEHOLDER_NOT_SUPPORTED" => 7,
        // 部分成功
        "PARTIAL_SUCCESS" => 8,
        // 超时 / 取消
        "DECOMPILE_TIMEOUT" | "CANCELLED" => 9,
        // 未分类
        _ => 1,
    }
}

/// 结构化告警；只进入 `warnings`，不改变退出码。
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Warning {
    /// 告警码。
    pub code: String,
    /// 面向人的说明。
    pub message: String,
    /// 结构化详情。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
    /// 相关路径（NDJSON 输出使用）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl Warning {
    /// 创建告警。
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            details: None,
            path: None,
        }
    }

    /// 附加详情。
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// 附加路径。
    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }
}

/// 将字节安全转换为可读文本片段（用于错误详情）。
pub fn excerpt_bytes(bytes: &[u8], max_chars: usize) -> String {
    let text = String::from_utf8_lossy(bytes);
    truncate_chars(&text, max_chars)
}

/// 按字符数截断，避免破坏 UTF-8。
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_match_design() {
        assert_eq!(exit_code_for("CONFIG_INVALID_JSON"), 2);
        assert_eq!(exit_code_for("CONFIG_NOT_FOUND"), 3);
        assert_eq!(exit_code_for("HTTP_TIMEOUT"), 4);
        assert_eq!(exit_code_for("RESPONSE_INVALID_XML"), 5);
        assert_eq!(exit_code_for("CLASS_NOT_FOUND"), 6);
        assert_eq!(exit_code_for("SQL_REJECTED"), 7);
        assert_eq!(exit_code_for("PARTIAL_SUCCESS"), 8);
        assert_eq!(exit_code_for("DECOMPILE_TIMEOUT"), 9);
        assert_eq!(exit_code_for("INTERNAL_ERROR"), 1);
    }

    #[test]
    fn http_error_details_are_structured() {
        let err = CosmicError::from_http_status(429, "sql", "slow down");
        assert_eq!(err.code, "HTTP_RATE_LIMITED");
        assert_eq!(err.exit_code, 4);
        assert!(err.is_retryable());
        let details = err.details.expect("details");
        assert_eq!(details["retryable"], Value::Bool(true));
        assert_eq!(details["httpStatus"], 429);
    }

    #[test]
    fn sql_error_codes_share_exit_4() {
        for code in [
            "SQL_API_ERROR",
            "SQL_API_UNAVAILABLE",
            "SQL_EXECUTION_FAILED",
            "SQL_PERMISSION_DENIED",
        ] {
            assert_eq!(exit_code_for(code), 4, "code={code}");
        }
    }
}
