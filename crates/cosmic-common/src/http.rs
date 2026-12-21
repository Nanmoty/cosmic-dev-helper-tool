//! HTTP 客户端封装：固定 UA、禁自动重定向、统一超时与错误映射。

use std::time::Duration;

use reqwest::blocking::{Client, RequestBuilder};
pub use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;

use crate::error::{CosmicError, excerpt_bytes};
use crate::fsutil::strip_utf8_bom;

/// 固定 User-Agent。
pub const USER_AGENT: &str = concat!("cosmic-dev-helper-tool/", env!("CARGO_PKG_VERSION"));

/// 轻量 HTTP 响应。
pub struct HttpResponse {
    /// 状态码。
    pub status: u16,
    /// 响应头。
    pub headers: HeaderMap,
    /// 原始响应字节。
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// 读取响应头（大小写不敏感）。
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// 响应正文（UTF-8 宽松解码，去 BOM）。
    pub fn text(&self) -> String {
        let bytes = strip_utf8_bom(&self.body);
        String::from_utf8_lossy(bytes).into_owned()
    }

    /// Body 前若干字符，用于错误详情。
    pub fn excerpt(&self, max_chars: usize) -> String {
        excerpt_bytes(&self.body, max_chars)
    }

    /// 要求 HTTP 2xx，否则映射为统一 HTTP 错误。
    pub fn ensure_success(&self, endpoint: &str) -> Result<(), CosmicError> {
        if (200..300).contains(&self.status) {
            Ok(())
        } else {
            Err(CosmicError::from_http_status(
                self.status,
                endpoint,
                &self.excerpt(500),
            ))
        }
    }
}

/// 基于 reqwest blocking 的客户端。
pub struct HttpClient {
    client: Client,
}

impl HttpClient {
    /// 创建客户端；禁用自动重定向，以便显式处理 302 鉴权失效。
    pub fn new(timeout_seconds: u64) -> Result<Self, CosmicError> {
        let client = Client::builder()
            .timeout(Duration::from_secs(timeout_seconds))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(USER_AGENT)
            .build()
            .map_err(|err| {
                CosmicError::internal(format!("初始化 HTTP 客户端失败：{err}"))
                    .with_hint("检查系统证书库与代理设置。")
            })?;
        Ok(Self { client })
    }

    /// GET 请求。
    pub fn get(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        endpoint: &str,
    ) -> Result<HttpResponse, CosmicError> {
        let request = apply_headers(self.client.get(url), headers, endpoint)?;
        self.execute(request, endpoint)
    }

    /// POST JSON 请求。
    pub fn post_json(
        &self,
        url: &str,
        body: &Value,
        headers: &[(&str, &str)],
        endpoint: &str,
    ) -> Result<HttpResponse, CosmicError> {
        let request = self.client.post(url).json(body);
        let request = apply_headers(request, headers, endpoint)?;
        self.execute(request, endpoint)
    }

    fn execute(
        &self,
        request: RequestBuilder,
        endpoint: &str,
    ) -> Result<HttpResponse, CosmicError> {
        let response = request
            .send()
            .map_err(|err| CosmicError::from_reqwest(&err, endpoint))?;
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = response
            .bytes()
            .map_err(|err| CosmicError::from_reqwest(&err, endpoint))?
            .to_vec();
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

/// 拼接 `domain + path` 并附加查询参数，返回完整 URL。
pub fn build_url(domain: &str, path: &str, pairs: &[(&str, &str)]) -> Result<String, CosmicError> {
    let base = format!("{}{}", domain.trim_end_matches('/'), path);
    let mut url = reqwest::Url::parse(&base).map_err(|err| {
        CosmicError::new("CONFIG_INVALID_DOMAIN", format!("无法构造端点 URL：{err}"))
            .with_details(serde_json::json!({ "domain": domain, "path": path }))
    })?;
    if !pairs.is_empty() {
        let mut query = url.query_pairs_mut();
        for (name, value) in pairs {
            query.append_pair(name, value);
        }
    }
    Ok(url.to_string())
}

fn apply_headers(
    mut request: RequestBuilder,
    headers: &[(&str, &str)],
    endpoint: &str,
) -> Result<RequestBuilder, CosmicError> {
    for (name, value) in headers {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|err| {
            CosmicError::internal(format!("非法请求头名 {name}：{err} endpoint={endpoint}"))
        })?;
        let value = HeaderValue::from_str(value).map_err(|err| {
            CosmicError::internal(format!("非法请求头值 {name}：{err} endpoint={endpoint}"))
        })?;
        request = request.header(name, value);
    }
    Ok(request)
}
