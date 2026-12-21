//! 配置文件读取与原子写入。

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::error::CosmicError;

/// 读取 JSON 文件；文件不存在时返回 `Ok(None)`。
///
/// 解析失败统一返回 `CONFIG_INVALID_JSON`，详情包含文件路径与行列号。
pub fn read_json_value(path: &Path) -> Result<Option<Value>, CosmicError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(CosmicError::new(
                "CONFIG_INVALID_JSON",
                format!("读取配置失败：{}（{}）", path.display(), err),
            )
            .with_details(serde_json::json!({ "path": path.display().to_string() })));
        }
    };
    let bytes = strip_utf8_bom(&bytes);
    if bytes.iter().all(|byte| byte.is_ascii_whitespace()) {
        return Ok(None);
    }
    serde_json::from_slice::<Value>(bytes)
        .map(Some)
        .map_err(|err| {
            CosmicError::new(
                "CONFIG_INVALID_JSON",
                format!(
                    "JSON 解析失败：{}（第 {} 行，第 {} 列）",
                    path.display(),
                    err.line(),
                    err.column()
                ),
            )
            .with_details(serde_json::json!({
                "path": path.display().to_string(),
                "line": err.line(),
                "column": err.column(),
            }))
        })
}

/// 去掉 UTF-8 BOM。
pub fn strip_utf8_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

/// 配置文件写锁。
///
/// 使用 `<config_dir>/.write.lock`；超过 60 秒的旧锁视为残留并清理。
pub struct WriteLock {
    path: PathBuf,
    acquired: bool,
}

impl WriteLock {
    /// 获取写锁；最多等待 10 秒。
    pub fn acquire(config_dir: &Path) -> Result<Self, CosmicError> {
        fs::create_dir_all(config_dir).map_err(|err| {
            CosmicError::new(
                "CONFIG_WRITE_FAILED",
                format!("无法创建配置目录 {}：{err}", config_dir.display()),
            )
        })?;
        let path = config_dir.join(".write.lock");
        let deadline = SystemTime::now() + Duration::from_secs(10);
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let _ = writeln!(file, "pid={}", std::process::id());
                    return Ok(Self {
                        path,
                        acquired: true,
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    if is_stale(&path) {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                    if SystemTime::now() >= deadline {
                        return Err(CosmicError::new(
                            "CONFIG_WRITE_FAILED",
                            format!("等待配置写锁超时：{}", path.display()),
                        )
                        .with_hint("确认没有其他 cosmic 进程正在写配置后重试。"));
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                Err(err) => {
                    return Err(CosmicError::new(
                        "CONFIG_WRITE_FAILED",
                        format!("创建配置写锁失败 {}：{err}", path.display()),
                    ));
                }
            }
        }
    }
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        if self.acquired {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn is_stale(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .map(|age| age > Duration::from_secs(60))
        .unwrap_or(false)
}

/// 持锁的一组配置写操作，保证环境/注册表/默认环境的一致性。
pub struct ConfigWriter {
    _lock: WriteLock,
}

impl ConfigWriter {
    /// 在配置目录获取写锁。
    pub fn acquire(config_dir: &Path) -> Result<Self, CosmicError> {
        Ok(Self {
            _lock: WriteLock::acquire(config_dir)?,
        })
    }

    /// 原子写入 JSON 文件：临时文件 + 备份 + 同目录 rename。
    pub fn write_json(&self, path: &Path, value: &Value) -> Result<(), CosmicError> {
        let dir = path
            .parent()
            .ok_or_else(|| CosmicError::new("CONFIG_WRITE_FAILED", "配置路径缺少父目录"))?;
        fs::create_dir_all(dir).map_err(|err| {
            CosmicError::new(
                "CONFIG_WRITE_FAILED",
                format!("无法创建目录 {}：{err}", dir.display()),
            )
        })?;
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| CosmicError::new("CONFIG_WRITE_FAILED", "配置文件名非法"))?;
        let mut text = serde_json::to_string_pretty(value).map_err(|err| {
            CosmicError::new("CONFIG_WRITE_FAILED", format!("序列化配置失败：{err}"))
        })?;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text = text.replace("\r\n", "\n");

        let temp_path = dir.join(format!(".{file_name}.tmp.{}", std::process::id()));
        let write_result = (|| -> std::io::Result<()> {
            let mut temp = File::create(&temp_path)?;
            temp.write_all(text.as_bytes())?;
            temp.sync_all()?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&temp_path);
            return Err(CosmicError::new(
                "CONFIG_WRITE_FAILED",
                format!("写入临时文件失败 {}：{err}", temp_path.display()),
            ));
        }

        if path.is_file() {
            let backup = dir.join(format!("{file_name}.bak"));
            fs::copy(path, &backup).map_err(|err| {
                CosmicError::new(
                    "CONFIG_WRITE_FAILED",
                    format!("备份配置失败 {}：{err}", backup.display()),
                )
            })?;
        }

        fs::rename(&temp_path, path).map_err(|err| {
            let _ = fs::remove_file(&temp_path);
            CosmicError::new(
                "CONFIG_WRITE_FAILED",
                format!("替换配置失败 {}：{err}", path.display()),
            )
        })?;
        Ok(())
    }
}

/// 在 JSON 数组中按 `id` upsert 一个对象，保留其他条目的未知字段。
pub fn upsert_array_entry(
    array: &mut Vec<Value>,
    id: &str,
    entry: Value,
) -> Result<(), CosmicError> {
    let entry_obj = entry
        .as_object()
        .ok_or_else(|| CosmicError::new("CONFIG_INVALID_JSON", "新配置条目必须是 JSON 对象"))?;
    for item in array.iter_mut() {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        if obj.get("id").and_then(Value::as_str) == Some(id) {
            for (key, value) in entry_obj {
                obj.insert(key.clone(), value.clone());
            }
            return Ok(());
        }
    }
    array.push(entry);
    Ok(())
}

/// 将文件内容读为 JSON 数组；不存在时返回空数组。
pub fn read_json_array(path: &Path) -> Result<Vec<Value>, CosmicError> {
    match read_json_value(path)? {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(CosmicError::new(
            "CONFIG_INVALID_JSON",
            format!("配置文件顶层必须是 JSON 数组：{}", path.display()),
        )
        .with_details(serde_json::json!({ "path": path.display().to_string() }))),
    }
}

/// 将文件内容读为 JSON 对象；不存在时返回空对象。
pub fn read_json_object(path: &Path) -> Result<serde_json::Map<String, Value>, CosmicError> {
    match read_json_value(path)? {
        None => Ok(serde_json::Map::new()),
        Some(Value::Object(map)) => Ok(map),
        Some(_) => Err(CosmicError::new(
            "CONFIG_INVALID_JSON",
            format!("配置文件顶层必须是 JSON 对象：{}", path.display()),
        )
        .with_details(serde_json::json!({ "path": path.display().to_string() }))),
    }
}

/// 确保父目录存在。
pub fn ensure_parent_dir(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}
