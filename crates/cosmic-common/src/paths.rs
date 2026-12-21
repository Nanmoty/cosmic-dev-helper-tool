//! 工具目录与配置文件路径解析。

use std::env;
use std::path::{Path, PathBuf};

use crate::error::CosmicError;

/// 三份配置文件的路径集合。
#[derive(Debug, Clone)]
pub struct ConfigFiles {
    /// 所选 `config.json`。
    pub config: PathBuf,
    /// 与 `config.json` 同目录的 `environments.json`。
    pub environments: PathBuf,
    /// 与 `config.json` 同目录的 `workspaces-registry.json`。
    pub registry: PathBuf,
    /// 配置目录。
    pub dir: PathBuf,
}

/// 解析工具根目录。
///
/// 顺序：`COSMIC_HOME` → 从可执行文件目录向上查找包含 `config/config.json` 的目录 →
/// 可执行文件目录。找不到可执行文件目录时退回当前目录。
pub fn tool_dir() -> PathBuf {
    if let Some(home) = non_empty_env("COSMIC_HOME") {
        return PathBuf::from(home);
    }
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .or_else(|| env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let mut cursor: &Path = &exe_dir;
    loop {
        if cursor.join("config").join("config.json").is_file() {
            return cursor.to_path_buf();
        }
        match cursor.parent() {
            Some(parent) => cursor = parent,
            None => break,
        }
    }
    exe_dir
}

/// 解析配置文件路径。
///
/// `cli_config` 与 `COSMIC_CONFIG` 指定的文件必须存在；默认查找
/// `<tool_dir>/config/config.json`。
pub fn resolve_config_files(cli_config: Option<&Path>) -> Result<ConfigFiles, CosmicError> {
    let explicit = match cli_config {
        Some(path) => Some(path.to_path_buf()),
        None => non_empty_env("COSMIC_CONFIG").map(PathBuf::from),
    };
    let config = match explicit {
        Some(path) => {
            if !path.is_file() {
                return Err(CosmicError::new(
                    "CONFIG_NOT_FOUND",
                    format!("config.json 不存在或不可读：{}", path.display()),
                )
                .with_details(serde_json::json!({ "path": path.display().to_string() }))
                .with_hint("检查 --config/COSMIC_CONFIG，或先准备 config/config.json。"));
            }
            path
        }
        None => {
            let default = tool_dir().join("config").join("config.json");
            if !default.is_file() {
                return Err(CosmicError::new(
                    "CONFIG_NOT_FOUND",
                    format!("未找到配置文件：{}", default.display()),
                )
                .with_details(serde_json::json!({ "path": default.display().to_string() }))
                .with_hint("在工具目录创建 config/config.json，或使用 --config 指定。"));
            }
            default
        }
    };
    let config = absolute(config);
    let dir = config
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    Ok(ConfigFiles {
        environments: dir.join("environments.json"),
        registry: dir.join("workspaces-registry.json"),
        dir,
        config,
    })
}

/// 解析初始化用配置文件路径：允许 `config.json` 尚不存在。
///
/// `cli_config`/`COSMIC_CONFIG` 指定时按该路径初始化，否则使用
/// `<tool_dir>/config/config.json`。
pub fn resolve_config_files_for_init(
    cli_config: Option<&Path>,
) -> Result<ConfigFiles, CosmicError> {
    let explicit = match cli_config {
        Some(path) => Some(path.to_path_buf()),
        None => non_empty_env("COSMIC_CONFIG").map(PathBuf::from),
    };
    let config = match explicit {
        Some(path) => absolute(path),
        None => tool_dir().join("config").join("config.json"),
    };
    let dir = config
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    Ok(ConfigFiles {
        environments: dir.join("environments.json"),
        registry: dir.join("workspaces-registry.json"),
        dir,
        config,
    })
}

/// Lib 数据库路径：`<tool_dir>/db/{env_id}_lib.db`。
pub fn lib_db_path(tool_dir: &Path, env_id: &str) -> PathBuf {
    tool_dir.join("db").join(format!("{env_id}_lib.db"))
}

/// 日志文件路径：`<tool_dir>/logs/cosmic.log`。
pub fn log_file_path(tool_dir: &Path) -> PathBuf {
    tool_dir.join("logs").join("cosmic.log")
}

/// 将相对路径按 `base` 展开为绝对路径；绝对路径原样返回。
pub fn resolve_against(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// 转为绝对路径（不做 canonicalize，路径可以尚不存在）。
pub fn absolute(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        return path;
    }
    match env::current_dir() {
        Ok(cwd) => cwd.join(path),
        Err(_) => path,
    }
}

/// 读取非空环境变量。
pub fn non_empty_env(key: &str) -> Option<String> {
    env::var(key).ok().filter(|value| !value.trim().is_empty())
}

/// 读取布尔型环境变量（`1/true/yes` 为真）。
pub fn env_flag(key: &str) -> bool {
    non_empty_env(key)
        .map(|value| matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_against_keeps_absolute() {
        let base = Path::new("C:/base");
        assert_eq!(
            resolve_against(base, Path::new("D:/other/x")),
            PathBuf::from("D:/other/x")
        );
        assert_eq!(
            resolve_against(base, Path::new("tools/cfr.jar")),
            PathBuf::from("C:/base").join("tools/cfr.jar")
        );
    }

    #[test]
    fn db_path_uses_env_id() {
        let path = lib_db_path(Path::new("C:/tool"), "cmhk_uat");
        assert!(path.ends_with("db/cmhk_uat_lib.db"));
    }
}
