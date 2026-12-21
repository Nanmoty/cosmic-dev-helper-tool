//! 通用校验、哈希与文本工具。

use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

/// 计算字节的 SHA-256，返回十六进制小写。
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    encode_hex(&hasher.finalize())
}

/// 流式计算文件的 SHA-256，返回十六进制小写。
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(encode_hex(&hasher.finalize()))
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// 当前 UTC 时间，格式 `2026-11-29T14:15:35Z`。
pub fn now_utc_iso8601() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// 当前 UTC 时间（毫秒精度），用于日志与性能记录。
pub fn now_utc_iso8601_millis() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

/// 当前 Unix 时间戳（秒）。
pub fn now_epoch_seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

/// 环境 id：`^[A-Za-z0-9_-]+$`。
pub fn is_valid_env_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// 租户 id：`^[A-Za-z0-9_-]+$`，且不含 CR/LF。
pub fn is_valid_tenant_id(value: &str) -> bool {
    is_valid_env_id(value)
}

/// 账套 id：`^[A-Za-z0-9_-]+$`，且不含 CR/LF。
pub fn is_valid_account_id(value: &str) -> bool {
    is_valid_env_id(value)
}

/// 元数据 Key/Number：`^[A-Za-z0-9_.-]+$`。
pub fn is_valid_metadata_key(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// 内部实体 Id：`^[0-9A-Za-z/+=]{4,}$`。
pub fn is_valid_entity_id(value: &str) -> bool {
    value.len() >= 4
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '+' | '='))
}

/// SQL 路由：`^[A-Za-z0-9_.-]+$`。
pub fn is_valid_db_route(value: &str) -> bool {
    is_valid_metadata_key(value)
}

/// 判断字符串是否仅由空白组成。
pub fn is_blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// 对密钥、Cookie、token 等敏感文本做日志脱敏。
pub fn redact_sensitive(text: &str) -> String {
    const KEYS: [&str; 8] = [
        "access_token",
        "app_token",
        "appSecret",
        "app_secret",
        "Authorization",
        "Cookie",
        "Set-Cookie",
        "password",
    ];
    let mut out = text.to_string();
    for key in KEYS {
        out = redact_after_key(&out, key);
    }
    out
}

fn redact_after_key(text: &str, key: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find(key) {
        let (before, after_key) = rest.split_at(pos + key.len());
        result.push_str(before);
        // 跳过键与值之间的分隔符，值到 , ; } ] 或换行为止整段替换为 ***。
        let bytes = after_key.as_bytes();
        let mut idx = 0;
        while idx < bytes.len() && matches!(bytes[idx], b'=' | b':' | b' ' | b'\t' | b'"' | b'\'') {
            idx += 1;
        }
        let value_start = idx;
        let mut value_end = after_key.len();
        while idx < bytes.len() {
            if matches!(bytes[idx], b',' | b';' | b'}' | b']' | b'\r' | b'\n') {
                value_end = idx;
                break;
            }
            idx += 1;
        }
        result.push_str(&after_key[..value_start]);
        result.push_str("***");
        rest = &after_key[value_end..];
    }
    result.push_str(rest);
    result
}

/// 计算源码文件名主干：`Bar$Inner` → `Bar`。
pub fn source_stem(simple_name: &str) -> &str {
    simple_name.split('$').next().unwrap_or(simple_name)
}

/// 判断是否 `-sources.jar`（大小写不敏感）。
pub fn is_sources_jar(jar_name: &str) -> bool {
    jar_name.to_ascii_lowercase().ends_with("-sources.jar")
}

/// 提取 artifact 主干：`foo-1.0.jar` / `foo-1.0-sources.jar` → `foo-1.0`。
pub fn jar_artifact_stem(jar_name: &str) -> String {
    let lower = jar_name.to_ascii_lowercase();
    let base = lower.strip_suffix(".jar").unwrap_or(&lower);
    let base = base.strip_suffix("-sources").unwrap_or(base);
    base.to_string()
}

/// 安全截断 SQL 文本用于日志（最多 2KB，按字符边界）。
pub fn truncate_for_log(text: &str) -> String {
    const MAX_BYTES: usize = 2048;
    if text.len() <= MAX_BYTES {
        return text.to_string();
    }
    let mut end = MAX_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validators_follow_design() {
        assert!(is_valid_env_id("demo_uat"));
        assert!(!is_valid_env_id("../evil"));
        assert!(is_valid_metadata_key("demo_paybill"));
        assert!(!is_valid_metadata_key("DEMO/E1"));
        assert!(is_valid_entity_id("DEMO/E1"));
        assert!(!is_valid_entity_id("ab"));
        assert!(is_valid_db_route("sys.meta"));
        assert!(!is_valid_db_route("sys meta"));
    }

    #[test]
    fn sha256_is_lowercase_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn source_stem_strips_inner_class() {
        assert_eq!(source_stem("Bar"), "Bar");
        assert_eq!(source_stem("Bar$Inner"), "Bar");
        assert_eq!(source_stem("Bar$1"), "Bar");
    }

    #[test]
    fn artifact_stem_matches_sources_variant() {
        assert_eq!(jar_artifact_stem("demo-api-1.0.jar"), "demo-api-1.0");
        assert_eq!(
            jar_artifact_stem("demo-api-1.0-sources.jar"),
            "demo-api-1.0"
        );
    }

    #[test]
    fn redaction_hides_secret_values() {
        let text = "Cookie: KERPSESSIONIDx=abc123; access_token=xyz appSecret: s3cr3t,";
        let redacted = redact_sensitive(text);
        assert!(!redacted.contains("abc123"));
        assert!(!redacted.contains("xyz"));
        assert!(!redacted.contains("s3cr3t"));
    }
}
