//! 只读调用重试：仅对 `details.retryable=true` 的错误做指数退避重试。

use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cosmic_common::CosmicError;

/// 默认重试次数（仅只读查询，可通过 `--retry` 覆盖）。
pub const DEFAULT_RETRY: u32 = 1;
/// 允许的最大重试次数。
pub const MAX_RETRY_LIMIT: u32 = 5;

/// 执行只读操作并在可重试错误上退避重试。
///
/// `on_retry(attempt, max_retries, error)` 在每次重试前触发，调用方应写入 stderr。
pub fn with_retry<T, F, R>(retries: u32, mut op: F, mut on_retry: R) -> Result<T, CosmicError>
where
    F: FnMut() -> Result<T, CosmicError>,
    R: FnMut(u32, u32, &CosmicError),
{
    with_retry_delay(retries, 300, &mut op, &mut on_retry)
}

fn with_retry_delay<T, F, R>(
    retries: u32,
    base_delay_ms: u64,
    op: &mut F,
    on_retry: &mut R,
) -> Result<T, CosmicError>
where
    F: FnMut() -> Result<T, CosmicError>,
    R: FnMut(u32, u32, &CosmicError),
{
    let max_retries = retries.min(MAX_RETRY_LIMIT);
    let mut attempt = 0u32;
    loop {
        match op() {
            Ok(value) => return Ok(value),
            Err(err) if attempt < max_retries && err.is_retryable() => {
                attempt += 1;
                on_retry(attempt, max_retries, &err);
                if base_delay_ms > 0 {
                    let backoff = base_delay_ms.saturating_mul(1u64 << (attempt - 1).min(4));
                    let jitter = jitter_millis();
                    thread::sleep(Duration::from_millis(backoff + jitter));
                }
            }
            Err(err) => return Err(err),
        }
    }
}

fn jitter_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u64::from(duration.subsec_nanos()) % 200)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn retryable_error() -> CosmicError {
        CosmicError::new("SQL_API_UNAVAILABLE", "服务不可用")
            .with_details(json!({ "retryable": true }))
    }

    fn fatal_error() -> CosmicError {
        CosmicError::new("SQL_EXECUTION_FAILED", "Table doesn't exist")
            .with_details(json!({ "retryable": false }))
    }

    #[test]
    fn retries_retryable_error_until_success() {
        let mut calls = 0;
        let mut events = Vec::new();
        let result = with_retry_delay(
            2,
            0,
            &mut || {
                calls += 1;
                if calls < 2 {
                    Err(retryable_error())
                } else {
                    Ok("ok")
                }
            },
            &mut |attempt, max, err| events.push((attempt, max, err.code.clone())),
        );
        assert_eq!(result.expect("result"), "ok");
        assert_eq!(calls, 2);
        assert_eq!(events, vec![(1, 2, "SQL_API_UNAVAILABLE".to_string())]);
    }

    #[test]
    fn does_not_retry_non_retryable_error() {
        let mut calls = 0;
        let result = with_retry_delay(
            3,
            0,
            &mut || -> Result<(), CosmicError> {
                calls += 1;
                Err(fatal_error())
            },
            &mut |_, _, _| panic!("should not retry"),
        );
        assert_eq!(result.expect_err("fatal").code, "SQL_EXECUTION_FAILED");
        assert_eq!(calls, 1);
    }

    #[test]
    fn stops_after_retry_limit() {
        let mut calls = 0;
        let mut events = 0;
        let result = with_retry_delay(
            2,
            0,
            &mut || -> Result<(), CosmicError> {
                calls += 1;
                Err(retryable_error())
            },
            &mut |_, _, _| events += 1,
        );
        assert_eq!(
            result.expect_err("still failing").code,
            "SQL_API_UNAVAILABLE"
        );
        assert_eq!(calls, 3);
        assert_eq!(events, 2);
    }

    #[test]
    fn zero_retries_calls_once() {
        let mut calls = 0;
        let result = with_retry_delay(
            0,
            0,
            &mut || -> Result<(), CosmicError> {
                calls += 1;
                Err(retryable_error())
            },
            &mut |_, _, _| panic!("should not retry"),
        );
        assert!(result.is_err());
        assert_eq!(calls, 1);
    }
}
