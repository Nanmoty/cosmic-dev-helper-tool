//! stderr NDJSON 进度、告警与调试输出。

use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};

use crate::error::Warning;
use crate::logging::Logger;

struct ReporterInner {
    quiet: bool,
    verbose: bool,
    logger: Logger,
    write_lock: Mutex<()>,
}

/// 线程安全的 stderr 报告器。
#[derive(Clone)]
pub struct Reporter {
    inner: Arc<ReporterInner>,
}

impl Reporter {
    /// 创建报告器。
    pub fn new(quiet: bool, verbose: bool, logger: Logger) -> Self {
        Self {
            inner: Arc::new(ReporterInner {
                quiet,
                verbose,
                logger,
                write_lock: Mutex::new(()),
            }),
        }
    }

    /// 是否开启调试输出。
    pub fn is_verbose(&self) -> bool {
        self.inner.verbose
    }

    /// 进度事件；`--quiet` 时抑制。
    pub fn progress(
        &self,
        stage: &str,
        current: Option<u64>,
        total: Option<u64>,
        jar: Option<&str>,
    ) {
        if self.inner.quiet {
            return;
        }
        let mut object = Map::new();
        object.insert("type".to_string(), Value::String("progress".to_string()));
        object.insert("stage".to_string(), Value::String(stage.to_string()));
        if let Some(current) = current {
            object.insert("current".to_string(), json!(current));
        }
        if let Some(total) = total {
            object.insert("total".to_string(), json!(total));
        }
        if let Some(jar) = jar {
            object.insert("jar".to_string(), Value::String(jar.to_string()));
        }
        self.emit(&Value::Object(object));
    }

    /// 告警事件；始终输出，并写入日志。
    pub fn warning(&self, warning: &Warning) {
        let mut object = Map::new();
        object.insert("type".to_string(), Value::String("warning".to_string()));
        object.insert("code".to_string(), Value::String(warning.code.clone()));
        object.insert(
            "message".to_string(),
            Value::String(warning.message.clone()),
        );
        if let Some(path) = &warning.path {
            object.insert("path".to_string(), Value::String(path.clone()));
        }
        if let Some(details) = &warning.details {
            object.insert("details".to_string(), details.clone());
        }
        self.emit(&Value::Object(object));
        self.inner
            .logger
            .warn("warning", &warning.code, &warning.message);
    }

    /// 调试事件；仅 `--verbose`。
    pub fn debug(&self, stage: &str, message: &str) {
        if !self.inner.verbose {
            return;
        }
        self.emit(&json!({
            "type": "debug",
            "stage": stage,
            "message": message,
        }));
        self.inner.logger.debug(stage, message);
    }

    fn emit(&self, value: &Value) {
        let Ok(text) = serde_json::to_string(value) else {
            return;
        };
        let Ok(_guard) = self.inner.write_lock.lock() else {
            return;
        };
        let stderr = std::io::stderr();
        let mut handle = stderr.lock();
        let _ = writeln!(handle, "{text}");
        let _ = handle.flush();
    }
}
