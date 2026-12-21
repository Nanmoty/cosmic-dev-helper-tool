//! Lib 命令：init/sync/find/source，以及规划中的结构查询命令。

use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};

use cosmic_common::error::{CosmicError, Warning};
use cosmic_common::paths;
use cosmic_lib::LibContext;

use crate::cli::{Cli, LibAction, LibClassQueryArgs};
use crate::context::{EnvContext, RunOutput, Runtime, Setup, resolve_environment};

/// `lib` 命令入口。
pub fn run(runtime: Runtime, cli: &Cli, action: LibAction) -> Result<RunOutput, CosmicError> {
    match action {
        LibAction::Init { force } => init(runtime, cli, force),
        LibAction::Sync { preview } => sync(runtime, cli, preview),
        LibAction::Find {
            class,
            package,
            jar_name,
        } => find(
            runtime,
            cli,
            &class,
            package.as_deref(),
            jar_name.as_deref(),
        ),
        LibAction::Source {
            class,
            jar_id,
            jar_name,
            force,
        } => source(
            runtime,
            cli,
            &class,
            jar_id.as_deref(),
            jar_name.as_deref(),
            force,
        ),
        LibAction::Methods(args) => planned("methods", &args),
        LibAction::Fields(args) => planned("fields", &args),
        LibAction::Hierarchy(args) => planned("hierarchy", &args),
        LibAction::References(args) => planned("references", &args),
        LibAction::Annotations(args) => planned("annotations", &args),
        LibAction::Dependencies(args) => planned("dependencies", &args),
    }
}

fn init(runtime: Runtime, cli: &Cli, force: bool) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let ctx = resolve_env(cli, &setup, false)?;
    let result = {
        let lib_context = lib_context(&ctx, &setup)?;
        lib_context.validate_lib_dir()?;
        cosmic_lib::init(&lib_context, force)?
    };
    let mut output = RunOutput::json(to_value(&result)?);
    finish_partial(&mut output, result.skipped_jar_count, false, &setup);
    Ok(output.with_env(&ctx))
}

fn sync(runtime: Runtime, cli: &Cli, preview: bool) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let ctx = resolve_env(cli, &setup, false)?;
    let result = {
        let lib_context = lib_context(&ctx, &setup)?;
        lib_context.validate_lib_dir()?;
        cosmic_lib::sync(&lib_context, preview)?
    };
    let mut output = RunOutput::json(to_value(&result)?);
    finish_partial(&mut output, result.skipped_jar_count, preview, &setup);
    Ok(output.with_env(&ctx))
}

fn find(
    runtime: Runtime,
    cli: &Cli,
    class_name: &str,
    package: Option<&str>,
    jar_name: Option<&str>,
) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let ctx = resolve_env(cli, &setup, true)?;
    let result = {
        let lib_context = lib_context(&ctx, &setup)?;
        lib_context.validate_lib_dir()?;
        cosmic_lib::find(&lib_context, class_name, package, jar_name)?
    };
    Ok(RunOutput::json(to_value(&result)?).with_env(&ctx))
}

fn source(
    runtime: Runtime,
    cli: &Cli,
    class_name: &str,
    jar_id: Option<&str>,
    jar_name: Option<&str>,
    force: bool,
) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let ctx = resolve_env(cli, &setup, true)?;
    let result = {
        let lib_context = lib_context(&ctx, &setup)?;
        lib_context.validate_lib_dir()?;
        cosmic_lib::source(&lib_context, class_name, jar_id, jar_name, force)?
    };
    Ok(RunOutput::json(to_value(&result)?).with_env(&ctx))
}

fn planned(command: &str, args: &LibClassQueryArgs) -> Result<RunOutput, CosmicError> {
    Err(CosmicError::new(
        "COMMAND_NOT_IMPLEMENTED",
        format!("`cosmic-dev-helper lib {command}` 为规划能力，当前版本尚未实现。"),
    )
    .with_details(json!({
        "command": format!("lib.{command}"),
        "class": args.class,
    }))
    .with_hint("该命令已在正式设计文档中保留，后续版本实现。"))
}

fn resolve_env(
    cli: &Cli,
    setup: &Setup,
    workspace_required: bool,
) -> Result<EnvContext, CosmicError> {
    let bundle = setup.bundle()?;
    resolve_environment(cli, bundle, &setup.runtime.tool_dir, workspace_required)
}

fn lib_context<'a>(ctx: &EnvContext, setup: &'a Setup) -> Result<LibContext<'a>, CosmicError> {
    let Some(lib_dir) = ctx.effective.lib_dir.as_deref() else {
        return Err(CosmicError::new(
            "LIB_DIR_MISSING",
            format!("环境 {} 未配置 lib_dir", ctx.env_id),
        )
        .with_details(json!({ "env": ctx.env_id }))
        .with_hint("在 environments.json 中配置 lib_dir（绝对路径）。"));
    };
    let lib_dir = paths::resolve_against(&setup.runtime.tool_dir, Path::new(lib_dir));
    Ok(LibContext {
        env_id: ctx.env_id.clone(),
        env_name: ctx.effective.name.clone(),
        lib_dir,
        db_path: paths::lib_db_path(&setup.runtime.tool_dir, &ctx.env_id),
        workspace: ctx.workspace.clone(),
        threads: ctx.effective.threads,
        java_path: ctx.effective.java_path.clone(),
        cfr_jar: ctx.effective.cfr_jar.clone(),
        max_nested_jar_depth: ctx.effective.max_nested_jar_depth,
        reporter: &setup.reporter,
    })
}

fn to_value<T: Serialize>(value: &T) -> Result<Value, CosmicError> {
    serde_json::to_value(value)
        .map_err(|err| CosmicError::internal(format!("序列化输出失败：{err}")))
}

fn finish_partial(output: &mut RunOutput, skipped: usize, preview: bool, setup: &Setup) {
    if skipped == 0 || preview {
        return;
    }
    setup.reporter.warning(
        &Warning::new(
            "PARTIAL_SUCCESS",
            format!("{skipped} 个 jar 被跳过（损坏或嵌套过深），已完成其余索引"),
        )
        .with_details(json!({ "skippedJars": skipped })),
    );
    output.exit_code = 8;
}
