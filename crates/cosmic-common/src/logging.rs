//! 简单文件日志：10MB 轮转、保留 5 份、敏感信息脱敏。

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::paths::log_file_path;
use crate::utils::{now_utc_iso8601_millis, redact_sensitive};

/// 日志级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    /// 调试。
    Debug,
    /// 信息。
    Info,
    /// 告警。
    Warn,
    /// 错误。
    Error,
}

impl LogLevel {
    /// 解析配置值。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "debug" => Some(Self::Debug),
            "info" => Some(Self::Info),
            "warn" | "warning" => Some(Self::Warn),
            "error" => Some(Self::Error),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

struct LogState {
    file: Option<File>,
    path: PathBuf,
}

/// 线程安全的日志句柄。
#[derive(Clone)]
pub struct Logger {
    state: Arc<Mutex<LogState>>,
    level: LogLevel,
    request_id: String,
}

impl Logger {
    /// 创建日志；目录不可写时降级为不写文件（不阻塞命令）。
    pub fn new(tool_dir: &Path, level: LogLevel, request_id: &str) -> Self {
        let path = log_file_path(tool_dir);
        let file = open_log(&path);
        Self {
            state: Arc::new(Mutex::new(LogState { file, path })),
            level,
            request_id: request_id.to_string(),
        }
    }

    /// 当前级别。
    pub fn level(&self) -> LogLevel {
        self.level
    }

    /// 写入一条日志；`code` 可为空。
    pub fn log(&self, level: LogLevel, module: &str, code: &str, message: &str) {
        if level < self.level {
            return;
        }
        let message = redact_sensitive(message);
        let code_part = if code.is_empty() {
            String::new()
        } else {
            format!(" code={code}")
        };
        let line = format!(
            "{} {} [{}] rid={}{} {}\n",
            now_utc_iso8601_millis(),
            level.as_str(),
            module,
            self.request_id,
            code_part,
            message
        );
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.file.is_none() {
            state.file = open_log(&state.path);
        }
        if let Some(file) = state.file.as_mut() {
            let should_rotate = file
                .metadata()
                .map(|meta| meta.len() > 10 * 1024 * 1024)
                .unwrap_or(false);
            if should_rotate {
                rotate(&state.path);
                state.file = open_log(&state.path);
            }
            if let Some(file) = state.file.as_mut() {
                let _ = file.write_all(line.as_bytes());
                let _ = file.flush();
            }
        }
    }

    /// DEBUG 日志。
    pub fn debug(&self, module: &str, message: &str) {
        self.log(LogLevel::Debug, module, "", message);
    }

    /// INFO 日志。
    pub fn info(&self, module: &str, message: &str) {
        self.log(LogLevel::Info, module, "", message);
    }

    /// WARN 日志。
    pub fn warn(&self, module: &str, code: &str, message: &str) {
        self.log(LogLevel::Warn, module, code, message);
    }

    /// ERROR 日志。
    pub fn error(&self, module: &str, code: &str, message: &str) {
        self.log(LogLevel::Error, module, code, message);
    }
}

fn open_log(path: &Path) -> Option<File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok()?;
    }
    OpenOptions::new().create(true).append(true).open(path).ok()
}

fn rotate(path: &Path) {
    let _ = fs::remove_file(format!("{}.5", path.display()));
    for index in (1..=4).rev() {
        let from = PathBuf::from(format!("{}.{index}", path.display()));
        let to = PathBuf::from(format!("{}.{}", path.display(), index + 1));
        if from.exists() {
            let _ = fs::rename(&from, &to);
        }
    }
    let first = PathBuf::from(format!("{}.1", path.display()));
    let _ = fs::rename(path, first);
}
