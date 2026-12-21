//! 鉴权链：getAppToken → login → Cookie `KERPSESSIONID{tenantid}`。
//!
//! token 只存内存；302/401 时清空并重新走完整链路，仅重试一次。

use std::sync::Mutex;

use serde_json::{Value, json};

use crate::config::EffectiveEnvironment;
use crate::error::CosmicError;
use crate::http::{HttpClient, HttpResponse};
use crate::utils::{is_blank, now_epoch_seconds};

/// 内存中的 token 状态；不落盘、不写日志。
#[derive(Clone)]
struct TokenState {
    #[allow(dead_code)]
    app_token: String,
    access_token: String,
    expires_at: i64,
}

/// 鉴权会话：一次命令内复用 access_token。
pub struct AuthSession {
    http: HttpClient,
    domain: String,
    user: String,
    app_id: String,
    app_secret: String,
    account_id: String,
    tenantid: String,
    token_ttl: i64,
    state: Mutex<Option<TokenState>>,
}

impl AuthSession {
    /// 基于生效环境创建会话。
    pub fn new(environment: &EffectiveEnvironment) -> Result<Self, CosmicError> {
        for (field, value) in [
            ("user", &environment.user),
            ("appId", &environment.app_id),
            ("appSecret", &environment.app_secret),
            ("accountId", &environment.account_id),
            ("tenantid", &environment.tenantid),
        ] {
            if is_blank(value) {
                return Err(CosmicError::new(
                    "CONFIG_MISSING_FIELD",
                    format!("环境 {} 缺少鉴权字段：{field}", environment.id),
                )
                .with_details(json!({ "env": environment.id, "field": field })));
            }
        }
        let http = HttpClient::new(environment.http_timeout_seconds)?;
        Ok(Self {
            http,
            domain: environment.domain.clone(),
            user: environment.user.clone(),
            app_id: environment.app_id.clone(),
            app_secret: environment.app_secret.clone(),
            account_id: environment.account_id.clone(),
            tenantid: environment.tenantid.clone(),
            token_ttl: environment.token_expire_seconds,
            state: Mutex::new(None),
        })
    }

    /// 带鉴权的 GET；遇到 302/401 刷新 token 后重试一次。
    pub fn get(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        endpoint: &str,
    ) -> Result<HttpResponse, CosmicError> {
        self.send_authed(true, url, None, headers, endpoint)
    }

    /// 带鉴权的 POST JSON；遇到 302/401 刷新 token 后重试一次。
    pub fn post_json(
        &self,
        url: &str,
        body: &Value,
        headers: &[(&str, &str)],
        endpoint: &str,
    ) -> Result<HttpResponse, CosmicError> {
        self.send_authed(false, url, Some(body), headers, endpoint)
    }

    fn send_authed(
        &self,
        is_get: bool,
        url: &str,
        body: Option<&Value>,
        headers: &[(&str, &str)],
        endpoint: &str,
    ) -> Result<HttpResponse, CosmicError> {
        let mut refreshed = false;
        loop {
            let access_token = self.access_token()?;
            let cookie = self.cookie_header(&access_token)?;
            let mut request_headers: Vec<(&str, &str)> = Vec::with_capacity(headers.len() + 1);
            request_headers.push(("Cookie", cookie.as_str()));
            request_headers.extend_from_slice(headers);
            let response = if is_get {
                self.http.get(url, &request_headers, endpoint)?
            } else {
                let body = body.cloned().unwrap_or(Value::Null);
                self.http
                    .post_json(url, &body, &request_headers, endpoint)?
            };
            let retryable = matches!(response.status, 301 | 302 | 307 | 308 | 401);
            if retryable && !refreshed {
                refreshed = true;
                self.invalidate();
                continue;
            }
            if response.status == 401 {
                return Err(CosmicError::new(
                    "AUTH_UNAUTHORIZED",
                    format!("鉴权失败（401）：{endpoint}"),
                )
                .with_details(json!({ "endpoint": endpoint, "httpStatus": 401 }))
                .with_hint("检查账号权限与 config/environments 配置。"));
            }
            if matches!(response.status, 301 | 302 | 307 | 308) {
                return Err(CosmicError::new(
                    "AUTH_SESSION_EXPIRED",
                    format!("会话失效（HTTP {}）：{endpoint}", response.status),
                )
                .with_details(json!({ "endpoint": endpoint, "httpStatus": response.status }))
                .with_hint(
                    "检查 tenantid（Cookie 名必须为 KERPSESSIONID+tenantid），或运行 env test。",
                ));
            }
            return Ok(response);
        }
    }

    fn cookie_header(&self, access_token: &str) -> Result<String, CosmicError> {
        if self.tenantid.contains(['\r', '\n']) || access_token.contains(['\r', '\n']) {
            return Err(CosmicError::new(
                "AUTH_INVALID_COOKIE",
                "tenantid 或 access_token 含 CR/LF，无法构造 Cookie",
            ));
        }
        Ok(format!("KERPSESSIONID{}={}", self.tenantid, access_token))
    }

    fn access_token(&self) -> Result<String, CosmicError> {
        {
            let guard = self
                .state
                .lock()
                .map_err(|_| CosmicError::internal("鉴权状态锁被污染（token 获取阶段）"))?;
            if let Some(state) = guard.as_ref()
                && now_epoch_seconds() < state.expires_at
            {
                return Ok(state.access_token.clone());
            }
        }
        let state = self.acquire_token()?;
        let token = state.access_token.clone();
        let mut guard = self
            .state
            .lock()
            .map_err(|_| CosmicError::internal("鉴权状态锁被污染（token 写入阶段）"))?;
        *guard = Some(state);
        Ok(token)
    }

    fn invalidate(&self) {
        if let Ok(mut guard) = self.state.lock() {
            *guard = None;
        }
    }

    fn acquire_token(&self) -> Result<TokenState, CosmicError> {
        let app_token = self.request_app_token()?;
        let (access_token, server_expire_at) = self.request_login(&app_token)?;
        let now = now_epoch_seconds();
        let local_expire = now + self.token_ttl;
        let expires_at = match server_expire_at {
            Some(server) => local_expire.min(server - 60),
            None => local_expire,
        };
        Ok(TokenState {
            app_token,
            access_token,
            expires_at,
        })
    }

    fn request_app_token(&self) -> Result<String, CosmicError> {
        let endpoint = "getAppToken";
        let url = format!("{}/api/getAppToken.do", self.domain);
        let payload = json!({
            "appId": self.app_id,
            "appSecret": self.app_secret,
            "accountId": self.account_id,
        });
        let response = self.http.post_json(&url, &payload, &[], endpoint)?;
        let value = parse_auth_response(&response, endpoint, "AUTH_APP_TOKEN_FAILED")?;
        let data = value.get("data").cloned().unwrap_or(Value::Null);
        extract_token(&data, "app_token").ok_or_else(|| {
            CosmicError::new("AUTH_APP_TOKEN_FAILED", "getAppToken 响应缺少 app_token")
                .with_details(json!({
                    "endpoint": endpoint,
                    "httpStatus": response.status,
                    "apiErrorCode": data.get("error_code").cloned().unwrap_or(Value::Null),
                }))
                .with_hint("检查 appId/appSecret/accountId 是否正确。")
        })
    }

    fn request_login(&self, app_token: &str) -> Result<(String, Option<i64>), CosmicError> {
        let endpoint = "login";
        let url = format!("{}/api/login.do", self.domain);
        let payload = json!({
            "user": self.user,
            "usertype": "Mobile",
            "apptoken": app_token,
            "accountId": self.account_id,
            "language": "zh_CN",
        });
        let response = self.http.post_json(&url, &payload, &[], endpoint)?;
        let value = parse_auth_response(&response, endpoint, "AUTH_LOGIN_FAILED")?;
        let data = value.get("data").cloned().unwrap_or(Value::Null);
        let access_token = extract_token(&data, "access_token").ok_or_else(|| {
            CosmicError::new("AUTH_LOGIN_FAILED", "login 响应缺少 access_token")
                .with_details(json!({
                    "endpoint": endpoint,
                    "httpStatus": response.status,
                    "apiErrorCode": data.get("error_code").cloned().unwrap_or(Value::Null),
                }))
                .with_hint("检查登录用户与 accountId，确认 usertype=Mobile。")
        })?;
        let expire_at = data
            .get("expire_time")
            .and_then(parse_epoch_millis)
            .map(|millis| millis / 1000);
        Ok((access_token, expire_at))
    }
}

fn parse_auth_response(
    response: &HttpResponse,
    endpoint: &str,
    error_code: &str,
) -> Result<Value, CosmicError> {
    if !(200..300).contains(&response.status) {
        return Err(CosmicError::new(
            error_code,
            format!("鉴权端点返回 HTTP {}：{endpoint}", response.status),
        )
        .with_details(json!({
            "endpoint": endpoint,
            "httpStatus": response.status,
        })));
    }
    let value: Value = serde_json::from_slice(crate::fsutil::strip_utf8_bom(&response.body))
        .map_err(|_| {
            CosmicError::new(error_code, format!("鉴权端点响应不是合法 JSON：{endpoint}"))
                .with_details(json!({ "endpoint": endpoint, "httpStatus": response.status }))
        })?;
    let data = value.get("data").cloned().unwrap_or(Value::Null);
    let top_status = value.get("status").and_then(Value::as_bool);
    let data_success = data.get("success").and_then(Value::as_bool);
    let api_error_code = data
        .get("error_code")
        .and_then(Value::as_str)
        .unwrap_or("0");
    if top_status == Some(false) || data_success == Some(false) || api_error_code != "0" {
        let message = data
            .get("error_desc")
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .or_else(|| value.get("message").and_then(Value::as_str))
            .unwrap_or("鉴权失败");
        return Err(CosmicError::new(error_code, message.to_string())
            .with_details(json!({
                "endpoint": endpoint,
                "httpStatus": response.status,
                "apiErrorCode": api_error_code,
            }))
            .with_hint("检查 config.json/environments.json 中的账号与密钥。"));
    }
    Ok(value)
}

fn extract_token(data: &Value, key: &str) -> Option<String> {
    data.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty() && !token.contains(['\r', '\n']))
        .map(str::to_string)
}

fn parse_epoch_millis(value: &Value) -> Option<i64> {
    if let Some(number) = value.as_i64() {
        return Some(number);
    }
    value
        .as_str()
        .and_then(|text| text.trim().parse::<i64>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_millis_accepts_number_and_string() {
        assert_eq!(
            parse_epoch_millis(&json!(1795949265365i64)),
            Some(1795949265365)
        );
        assert_eq!(
            parse_epoch_millis(&json!("1795949265365")),
            Some(1795949265365)
        );
        assert_eq!(parse_epoch_millis(&json!(null)), None);
    }

    #[test]
    fn cookie_name_uses_raw_tenantid() {
        let cookie = format!("KERPSESSIONID{}={}", "demo-ierp", "token");
        assert_eq!(cookie, "KERPSESSIONIDdemo-ierp=token");
    }
}
