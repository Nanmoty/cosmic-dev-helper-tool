//! 工作区命令：list/show/add 与规划中的 remove/scan。

use std::path::Path;

use serde_json::json;

use cosmic_common::config;
use cosmic_common::error::CosmicError;
use cosmic_common::paths;

use crate::cli::{Cli, WorkspaceAction};
use crate::context::{RunOutput, Runtime, Setup, display_path};

/// `workspace` 命令入口。
pub fn run(runtime: Runtime, cli: &Cli, action: WorkspaceAction) -> Result<RunOutput, CosmicError> {
    match action {
        WorkspaceAction::List => list(runtime, cli),
        WorkspaceAction::Show { path } => show(runtime, cli, &path),
        WorkspaceAction::Add { id, path } => add(runtime, cli, &id, &path),
        WorkspaceAction::Remove { .. } => planned("workspace remove", "删除工作区关联"),
        WorkspaceAction::Scan { .. } => planned("workspace scan", "识别项目结构"),
    }
}

fn planned(command: &str, capability: &str) -> Result<RunOutput, CosmicError> {
    Err(CosmicError::new(
        "COMMAND_NOT_IMPLEMENTED",
        format!("规划能力，当前版本未实现：{command}（{capability}）"),
    )
    .with_hint("当前可通过手工编辑 workspaces-registry.json 完成对应操作。"))
}

fn list(runtime: Runtime, cli: &Cli) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let bundle = setup.bundle()?;
    let workspaces: Vec<serde_json::Value> = bundle
        .registry
        .iter()
        .map(|binding| {
            json!({
                "id": binding.id,
                "path": binding.path,
            })
        })
        .collect();
    Ok(RunOutput::json(json!({ "workspaces": workspaces })))
}

fn show(runtime: Runtime, cli: &Cli, path: &Path) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let bundle = setup.bundle()?;
    let binding = config::find_workspace_by_path(&bundle.registry, path).ok_or_else(|| {
        CosmicError::new(
            "WORKSPACE_NOT_FOUND",
            format!("未注册的工作区路径：{}", display_path(path)),
        )
        .with_details(json!({
            "path": display_path(path),
            "workspaces": workspace_summaries(bundle),
        }))
        .with_hint("运行 `cosmic-dev-helper workspace add --id <id> --path <path>` 注册工作区。")
    })?;
    Ok(RunOutput::json(json!({
        "workspace": {
            "id": binding.id,
            "path": binding.path,
        }
    })))
}

fn add(runtime: Runtime, cli: &Cli, id: &str, path: &Path) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let bundle = setup.bundle()?;
    if bundle.environment(id).is_none() {
        return Err(
            CosmicError::new("ENV_NOT_FOUND", format!("环境不存在：{id}"))
                .with_details(json!({
                    "environments": config::environment_summaries(&bundle.environments),
                }))
                .with_hint("先运行 `cosmic-dev-helper env add` 创建环境，再绑定工作区。"),
        );
    }
    if !path.is_dir() {
        return Err(CosmicError::new(
            "WORKSPACE_NOT_FOUND",
            format!("工作区路径不存在：{}", display_path(path)),
        )
        .with_details(json!({ "path": display_path(path) })));
    }
    let absolute = paths::absolute(path.to_path_buf());
    let stored = display_path(&absolute);
    config::save_workspace(&bundle.files, id, &stored)?;
    Ok(RunOutput::json(json!({
        "workspace": {
            "id": id,
            "path": stored,
        }
    })))
}

fn workspace_summaries(bundle: &config::ConfigBundle) -> Vec<serde_json::Value> {
    bundle
        .registry
        .iter()
        .map(|binding| json!({ "id": binding.id, "path": binding.path }))
        .collect()
}
