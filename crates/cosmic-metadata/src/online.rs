//! 在线元数据端点：getFormMetadata / getEntityMetadata / getFormDeployFile，
//! 以及 P1 runtime 透传。

use serde_json::Value;

use cosmic_common::auth::AuthSession;
use cosmic_common::error::{CosmicError, truncate_chars};
use cosmic_common::http::{HttpResponse, build_url};

/// 在线 XML 响应。
pub struct FetchedXml {
    /// 端点名称（用于错误详情）。
    pub endpoint: String,
    /// 完整 URL（不含 Cookie）。
    pub url: String,
    /// 原始响应字节。
    pub bytes: Vec<u8>,
}

/// runtime JSON 响应。
pub struct FetchedJson {
    /// 端点名称。
    pub endpoint: String,
    /// 完整 URL。
    pub url: String,
    /// 原始响应字节。
    pub bytes: Vec<u8>,
    /// 解析后的 JSON。
    pub json: Value,
}

/// 在线元数据客户端。
pub struct OnlineMetadata<'a> {
    auth: &'a AuthSession,
    domain: &'a str,
}

impl<'a> OnlineMetadata<'a> {
    /// 创建客户端。
    pub fn new(auth: &'a AuthSession, domain: &'a str) -> Self {
        Self { auth, domain }
    }

    /// 设计时表单。
    pub fn fetch_form(&self, key: &str) -> Result<FetchedXml, CosmicError> {
        self.fetch_xml(
            "/metadata/getFormMetadata.do",
            "getFormMetadata",
            &[("formId", key)],
        )
    }

    /// 设计时实体。
    pub fn fetch_entity(&self, key: &str) -> Result<FetchedXml, CosmicError> {
        self.fetch_xml(
            "/metadata/getEntityMetadata.do",
            "getEntityMetadata",
            &[("entityId", key)],
        )
    }

    /// 部署元数据。
    pub fn fetch_deploy(&self, key: &str) -> Result<FetchedXml, CosmicError> {
        self.fetch_xml(
            "/metadata/getFormDeployFile.do",
            "getFormDeployFile",
            &[("formId", key)],
        )
    }

    /// P1 runtime：原样透传参数并返回 JSON。
    pub fn fetch_runtime(
        &self,
        path: &str,
        endpoint: &str,
        pairs: &[(&str, &str)],
    ) -> Result<FetchedJson, CosmicError> {
        let url = build_url(self.domain, path, pairs)?;
        let response = self.auth.get(&url, &[("Accept", "*/*")], endpoint)?;
        response.ensure_success(endpoint)?;
        if let Some(err) = api_error(&response, endpoint) {
            return Err(err);
        }
        let text = response.text();
        if text.trim().is_empty() {
            return Err(empty_response(endpoint, &url));
        }
        let json: Value = serde_json::from_str(&text).map_err(|err| {
            CosmicError::new(
                "RESPONSE_INVALID_JSON",
                format!("runtime 端点响应不是合法 JSON：{endpoint}"),
            )
            .with_details(serde_json::json!({
                "endpoint": endpoint,
                "url": url,
                "error": err.to_string(),
                "excerpt": truncate_chars(&text, 200),
            }))
        })?;
        Ok(FetchedJson {
            endpoint: endpoint.to_string(),
            url,
            bytes: response.body.clone(),
            json,
        })
    }

    fn fetch_xml(
        &self,
        path: &str,
        endpoint: &str,
        pairs: &[(&str, &str)],
    ) -> Result<FetchedXml, CosmicError> {
        let url = build_url(self.domain, path, pairs)?;
        let response = self.auth.get(&url, &[("Accept", "*/*")], endpoint)?;
        response.ensure_success(endpoint)?;
        if let Some(err) = api_error(&response, endpoint) {
            return Err(err);
        }
        if response.body.iter().all(u8::is_ascii_whitespace) {
            return Err(empty_response(endpoint, &url));
        }
        Ok(FetchedXml {
            endpoint: endpoint.to_string(),
            url,
            bytes: response.body,
        })
    }
}

fn empty_response(endpoint: &str, url: &str) -> CosmicError {
    CosmicError::new(
        "METADATA_NOT_FOUND",
        format!("元数据端点返回空响应：{endpoint}"),
    )
    .with_details(serde_json::json!({ "endpoint": endpoint, "url": url }))
    .with_hint("确认元数据 Key/Number 存在且当前账号有权限。")
}

/// 识别 HTTP 200 + `Cosmic-Status: 0` + 错误 JSON。
fn api_error(response: &HttpResponse, endpoint: &str) -> Option<CosmicError> {
    let cosmic_status = response
        .header("Cosmic-Status")
        .or_else(|| response.header("cosmic-status"))
        .map(str::trim);
    let text = response.text();
    let trimmed = text.trim_start();
    let looks_json = trimmed.starts_with('[') || trimmed.starts_with('{');
    if !looks_json && cosmic_status != Some("0") {
        return None;
    }
    let parsed = if looks_json {
        serde_json::from_str::<Value>(trimmed).ok()
    } else {
        None
    };
    let error_info = parsed.as_ref().and_then(extract_error_info);
    if error_info.is_none() && cosmic_status != Some("0") {
        return None;
    }
    let message = error_info
        .clone()
        .unwrap_or_else(|| "元数据接口返回错误".to_string());
    Some(
        CosmicError::new("METADATA_API_ERROR", message)
            .with_details(serde_json::json!({
                "endpoint": endpoint,
                "cosmicStatus": cosmic_status,
                "errorInfo": error_info,
                "bodyExcerpt": truncate_chars(trimmed, 500),
            }))
            .with_hint(
                "确认 --form/--entity 使用元数据 Key/Number（不是内部 Id），并检查账号权限。",
            ),
    )
}

fn extract_error_info(value: &Value) -> Option<String> {
    match value {
        Value::Array(items) => items.iter().find_map(extract_error_info),
        Value::Object(map) => {
            for key in ["errorInfo", "error_info", "message", "errorMessage"] {
                if let Some(text) = map.get(key).and_then(Value::as_str) {
                    let text = text.trim();
                    if !text.is_empty() {
                        return Some(text.to_string());
                    }
                }
            }
            None
        }
        Value::String(text) => {
            let text = text.trim();
            if text.is_empty() {
                None
            } else {
                Some(text.to_string())
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_common::http::{HeaderMap, HeaderValue};

    fn response(status_header: Option<&str>, body: &str) -> HttpResponse {
        let mut headers = HeaderMap::new();
        if let Some(value) = status_header {
            headers.insert(
                "Cosmic-Status",
                HeaderValue::from_str(value).expect("header"),
            );
        }
        HttpResponse {
            status: 200,
            headers,
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn detects_cosmic_status_error_json() {
        let response = response(Some("0"), r#"[{"errorInfo":"查询主键值不允许为空"}]"#);
        let err = api_error(&response, "getFormMetadata").expect("error");
        assert_eq!(err.code, "METADATA_API_ERROR");
        assert!(err.message.contains("查询主键值不允许为空"));
    }

    #[test]
    fn xml_body_without_error_status_is_not_error() {
        let response = response(Some("1"), "<FormMetadata><Key>k</Key></FormMetadata>");
        assert!(api_error(&response, "getFormMetadata").is_none());
    }

    #[test]
    fn json_error_is_detected_without_header() {
        let response = response(None, r#"[{"errorInfo":"bad key"}]"#);
        let err = api_error(&response, "getEntityMetadata").expect("error");
        assert_eq!(err.code, "METADATA_API_ERROR");
    }

    #[test]
    fn normal_json_without_error_is_not_error() {
        let response = response(None, r#"{"data":{"success":true}}"#);
        assert!(api_error(&response, "runtime").is_none());
    }

    #[test]
    fn url_encodes_query_pairs() {
        let url = build_url(
            "https://example.com/ierp",
            "/metadata/getFormMetadata.do",
            &[("formId", "cas_payapplybill")],
        )
        .expect("url");
        assert_eq!(
            url,
            "https://example.com/ierp/metadata/getFormMetadata.do?formId=cas_payapplybill"
        );
    }
}
