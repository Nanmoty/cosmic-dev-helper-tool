//! 命令执行上下文：配置、环境、工作区、进度与输出信封。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};

use cosmic_common::config::{ConfigBundle, EffectiveEnvironment};
use cosmic_common::error::CosmicError;
use cosmic_common::logging::{LogLevel, Logger};
use cosmic_common::progress::Reporter;
use cosmic_common::{config, paths};

use crate::cli::Cli;

/// 单次进程的元信息。
#[derive(Clone)]
pub struct Runtime {
    /// 请求 id。
    pub request_id: String,
    /// 命令名。
    pub command: &'static str,
    /// 启动时间。
    pub started: Instant,
    /// 工具目录。
    pub tool_dir: PathBuf,
}

impl Runtime {
    /// 创建运行时。
    pub fn new(command: &'static str) -> Self {
        Self {
            request_id: ulid::Ulid::generate().to_string(),
            command,
            started: Instant::now(),
            tool_dir: paths::tool_dir(),
        }
    }
}

/// 公共执行上下文。
pub struct Setup {
    /// 运行时。
    pub runtime: Runtime,
    /// 进度与日志。
    pub reporter: Reporter,
    /// 配置；`require_config=false` 时为 None。
    pub bundle: Option<ConfigBundle>,
}

impl Setup {
    /// 加载工具目录、日志与配置。
    pub fn load(runtime: Runtime, cli: &Cli, require_config: bool) -> Result<Self, CosmicError> {
        let level = if cli.verbose {
            LogLevel::Debug
        } else {
            env::var("COSMIC_LOG_LEVEL")
                .ok()
                .and_then(|text| LogLevel::parse(&text))
                .unwrap_or(LogLevel::Warn)
        };
        let logger = Logger::new(&runtime.tool_dir, level, &runtime.request_id);
        let reporter = Reporter::new(cli.quiet || cli.no_progress, cli.verbose, logger);
        let bundle = if require_config {
            let files = paths::resolve_config_files(cli.config.as_deref())?;
            let bundle = config::load_config_bundle(files)?;
            for warning in &bundle.warnings {
                reporter.warning(warning);
            }
            Some(bundle)
        } else {
            None
        };
        Ok(Self {
            runtime,
            reporter,
            bundle,
        })
    }

    /// 已加载的配置。
    pub fn bundle(&self) -> Result<&ConfigBundle, CosmicError> {
        self.bundle
            .as_ref()
            .ok_or_else(|| CosmicError::internal("内部错误：命令需要配置但未加载"))
    }
}

/// 解析后的环境与工作区。
pub struct EnvContext {
    /// 环境 id。
    pub env_id: String,
    /// 生效环境。
    pub effective: EffectiveEnvironment,
    /// 解析出的工作区。
    pub workspace: Option<PathBuf>,
}

impl EnvContext {
    /// 为解析出环境后的错误补充 `execution.env`。
    pub fn attach<T>(&self, result: Result<T, CosmicError>) -> Result<T, CosmicError> {
        result.map_err(|err| err.with_execution_env(self.env_id.clone()))
    }
}

/// 按 CLI/env/registry 顺序选择环境与工作区。
///
/// `workspace_required` 只影响显式给出的工作区路径：显式路径不存在时
/// 返回 `WORKSPACE_NOT_FOUND`；未显式给出时允许为空。
pub fn resolve_environment(
    cli: &Cli,
    bundle: &ConfigBundle,
    tool_dir: &Path,
    workspace_required: bool,
) -> Result<EnvContext, CosmicError> {
    let cli_env = non_empty(cli.env.as_deref());
    let cosmic_env_value = env::var("COSMIC_ENV").ok();
    let cosmic_env = non_empty(cosmic_env_value.as_deref());
    let cli_workspace = cli.workspace.as_deref();
    let cosmic_workspace = env::var("COSMIC_WORKSPACE")
        .ok()
        .filter(|text| !text.trim().is_empty())
        .map(PathBuf::from);

    let selection_workspace = if cli_env.is_some() || cosmic_env.is_some() {
        None
    } else {
        cli_workspace.or(cosmic_workspace.as_deref())
    };
    let env_id = config::select_environment(bundle, cli_env, cosmic_env, selection_workspace)?;
    let effective = config::effective_environment(bundle, &env_id, tool_dir)?;
    let workspace = config::resolve_workspace(
        cli_workspace,
        cosmic_workspace.as_deref(),
        bundle,
        &env_id,
        workspace_required,
    )?;
    Ok(EnvContext {
        env_id,
        effective,
        workspace,
    })
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|value| !value.is_empty())
}

/// 命令结果体。
pub enum OutputBody {
    /// JSON 数据。
    Json(Value),
    /// 直接写 stdout 的原始字节。
    Raw(Vec<u8>),
}

/// 命令执行结果。
pub struct RunOutput {
    /// 输出体。
    pub body: OutputBody,
    /// 环境 id。
    pub env: Option<String>,
    /// 是否部分成功。
    pub exit_code: i32,
    /// `--output` 是否已由命令写入。
    pub output_written: bool,
}

impl RunOutput {
    /// JSON 成功结果。
    pub fn json(data: Value) -> Self {
        Self {
            body: OutputBody::Json(data),
            env: None,
            exit_code: 0,
            output_written: false,
        }
    }

    /// 附加环境。
    pub fn with_env(mut self, ctx: &EnvContext) -> Self {
        self.env = Some(ctx.env_id.clone());
        self
    }
}

fn execution(runtime: &Runtime, env_id: Option<&str>) -> Value {
    json!({
        "command": runtime.command,
        "requestId": runtime.request_id,
        "durationMs": runtime.started.elapsed().as_millis() as u64,
        "toolVersion": env!("CARGO_PKG_VERSION"),
        "env": env_id,
    })
}

/// 构建成功信封。
pub fn success_envelope(runtime: &Runtime, output: &RunOutput) -> Value {
    let data = match &output.body {
        OutputBody::Json(value) => value.clone(),
        OutputBody::Raw(_) => Value::Null,
    };
    json!({
        "success": true,
        "data": data,
        "error": null,
        "execution": execution(runtime, output.env.as_deref()),
    })
}

/// 构建失败信封。
pub fn error_envelope(runtime: &Runtime, error: &CosmicError) -> Value {
    json!({
        "success": false,
        "data": {},
        "error": error.to_json(),
        "execution": execution(runtime, error.execution_env.as_deref()),
    })
}

/// 输出路径展示为 UTF-8。
pub fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// 写任意字节到文件。
pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), CosmicError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| {
            CosmicError::new(
                "OUTPUT_WRITE_FAILED",
                format!("无法创建输出目录 {}：{err}", display_path(parent)),
            )
            .with_details(json!({ "path": display_path(parent) }))
        })?;
    }
    fs::write(path, bytes).map_err(|err| {
        CosmicError::new(
            "OUTPUT_WRITE_FAILED",
            format!("无法写入输出文件 {}：{err}", display_path(path)),
        )
        .with_details(json!({ "path": display_path(path) }))
        .with_hint("检查路径是否可写。")
    })
}

/// 写 JSON 信封到文件。
pub fn write_json(path: &Path, value: &Value) -> Result<(), CosmicError> {
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|err| CosmicError::internal(format!("序列化输出失败：{err}")))?;
    bytes.push(b'\n');
    write_bytes(path, &bytes)
}
