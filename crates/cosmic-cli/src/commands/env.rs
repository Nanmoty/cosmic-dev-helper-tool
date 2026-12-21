//! 环境命令：init/add/list/show/test 与规划中的 remove/default。

use std::io::Read;

use serde_json::json;

use cosmic_common::auth::AuthSession;
use cosmic_common::config::{self, ConfigBundle, EnvironmentConfig};
use cosmic_common::error::CosmicError;
use cosmic_common::paths;
use cosmic_metadata::online::OnlineMetadata;
use cosmic_sql::{CosmicSqlClient, guard_read_only};

use crate::cli::{Cli, EnvAction, EnvAddArgs};
use crate::context::{EnvContext, RunOutput, Runtime, Setup};

/// `env` 命令入口。
pub fn run(runtime: Runtime, cli: &Cli, action: EnvAction) -> Result<RunOutput, CosmicError> {
    match action {
        EnvAction::Init => init(runtime, cli),
        EnvAction::Add(args) => add(runtime, cli, args),
        EnvAction::List => list(runtime, cli),
        EnvAction::Show { id, show_secrets } => show(runtime, cli, &id, show_secrets),
        EnvAction::Test { id } => test(runtime, cli, &id),
        EnvAction::Remove { .. } => planned("env remove", "删除环境"),
        EnvAction::Default { .. } => planned("env default", "设置默认环境"),
    }
}

fn planned(command: &str, capability: &str) -> Result<RunOutput, CosmicError> {
    Err(CosmicError::new(
        "COMMAND_NOT_IMPLEMENTED",
        format!("规划能力，当前版本未实现：{command}（{capability}）"),
    )
    .with_hint("当前可通过手工编辑 config.json / environments.json 完成对应操作。"))
}

/// 验证 SQL：`sys` 路由查询预置账号。
const VERIFY_DB_ROUTE: &str = "sys";
/// 验证 SQL 文本。
const VERIFY_SQL: &str = "SELECT fid,fnumber FROM t_sec_user WHERE fid = 1;";
/// 验证元数据表单。
const VERIFY_FORM: &str = "pc_devportal_main";

fn init(runtime: Runtime, cli: &Cli) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, false)?;
    let files = paths::resolve_config_files_for_init(cli.config.as_deref())?;
    let created = config::init_config_files(&files)?;
    setup.reporter.debug(
        "env.init",
        &format!(
            "created={}",
            created
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(",")
        ),
    );
    Ok(RunOutput::json(json!({})))
}

fn add(runtime: Runtime, cli: &Cli, args: EnvAddArgs) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let bundle = setup.bundle()?;
    let app_secret = resolve_app_secret(&args)?;
    let environment = EnvironmentConfig {
        id: args.id.clone(),
        name: Some(args.name),
        domain: Some(args.domain),
        sql_api_url: args.sql_api_url,
        user: args.user,
        app_id: args.app_id,
        app_secret,
        tenantid: Some(args.tenantid),
        account_id: Some(args.account_id),
        lib_dir: args.lib_dir,
    };
    let mut validation_warnings = Vec::new();
    config::validate_environment(&environment, 0, &mut validation_warnings)?;
    for warning in &validation_warnings {
        setup.reporter.warning(warning);
    }

    let effective = effective_with(bundle, &environment, &setup.runtime.tool_dir)?;
    verify_environment(&effective)?;

    config::save_environment(&bundle.files, &environment, None, args.set_default)?;

    Ok(RunOutput::json(json!({
        "env": environment.id,
        "saved": true,
    }))
    .with_env(&EnvContext {
        env_id: environment.id.clone(),
        effective,
        workspace: None,
    }))
}

fn list(runtime: Runtime, cli: &Cli) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let bundle = setup.bundle()?;
    let default_env = bundle
        .global
        .default_env
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let items: Vec<serde_json::Value> = bundle
        .environments
        .iter()
        .map(|environment| {
            let mut item = environment.to_json_value();
            if let Some(object) = item.as_object_mut() {
                object.remove("appSecret");
            }
            item["default"] = json!(default_env == Some(environment.id.as_str()));
            item
        })
        .collect();
    Ok(RunOutput::json(json!({ "environments": items })))
}

fn show(
    runtime: Runtime,
    cli: &Cli,
    id: &str,
    show_secrets: bool,
) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let bundle = setup.bundle()?;
    let environment = find_environment(bundle, id)?;
    let effective = config::effective_environment(bundle, id, &setup.runtime.tool_dir)?;
    let mut value = environment.to_json_value();
    if !show_secrets && let Some(object) = value.as_object_mut() {
        object.remove("appSecret");
    }
    Ok(RunOutput::json(value).with_env(&EnvContext {
        env_id: id.to_string(),
        effective,
        workspace: config::resolve_workspace(None, None, bundle, id, false)?,
    }))
}

/// 按 `--app-secret-stdin` → `--app-secret` → `COSMIC_APP_SECRET` 解析应用密钥。
fn resolve_app_secret(args: &EnvAddArgs) -> Result<Option<String>, CosmicError> {
    if args.app_secret_stdin {
        let mut buffer = String::new();
        std::io::stdin().read_to_string(&mut buffer).map_err(|err| {
            CosmicError::new("INVALID_ARGUMENT", format!("读取标准输入失败：{err}")).with_hint(
                "通过管道向 --app-secret-stdin 提供应用密钥，例如 Get-Content secret.txt | cosmic-dev-helper env add --app-secret-stdin ...",
            )
        })?;
        return parse_secret_buffer(&buffer).map(Some);
    }
    if let Some(secret) = args
        .app_secret
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Ok(Some(secret.to_string()));
    }
    Ok(std::env::var("COSMIC_APP_SECRET")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty()))
}

fn parse_secret_buffer(buffer: &str) -> Result<String, CosmicError> {
    let secret = buffer.trim();
    if secret.is_empty() {
        return Err(
            CosmicError::new("INVALID_ARGUMENT", "--app-secret-stdin 未读取到应用密钥")
                .with_hint("通过管道向 --app-secret-stdin 提供应用密钥。"),
        );
    }
    Ok(secret.to_string())
}

fn test(runtime: Runtime, cli: &Cli, id: &str) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let bundle = setup.bundle()?;
    find_environment(bundle, id)?;

    let effective = config::effective_environment(bundle, id, &setup.runtime.tool_dir)?;
    let sql_rows =
        verify_environment(&effective).map_err(|err| err.with_execution_env(id.to_string()))?;
    let sql_status = if sql_rows.is_some() {
        "ok"
    } else {
        setup.reporter.warning(&cosmic_common::error::Warning::new(
            "SQL_API_URL_MISSING",
            format!("环境 {id} 未配置 sql_api_url，已跳过 SQL 验证"),
        ));
        "skipped"
    };

    Ok(RunOutput::json(json!({
        "env": id,
        "appToken": "ok",
        "accessToken": "ok",
        "metadata": "ok",
        "sql": sql_status,
    }))
    .with_env(&EnvContext {
        env_id: id.to_string(),
        effective,
        workspace: None,
    }))
}

fn find_environment<'a>(
    bundle: &'a ConfigBundle,
    id: &str,
) -> Result<&'a EnvironmentConfig, CosmicError> {
    bundle.environment(id).ok_or_else(|| {
        CosmicError::new("ENV_NOT_FOUND", format!("环境不存在：{id}")).with_details(json!({
            "environments": config::environment_summaries(&bundle.environments),
        }))
    })
}

fn effective_with(
    bundle: &ConfigBundle,
    environment: &EnvironmentConfig,
    tool_dir: &std::path::Path,
) -> Result<cosmic_common::config::EffectiveEnvironment, CosmicError> {
    let mut merged = bundle.clone();
    merged
        .environments
        .retain(|existing| existing.id != environment.id);
    merged.environments.push(environment.clone());
    config::effective_environment(&merged, &environment.id, tool_dir)
}

/// 鉴权 → 元数据检查 →（可选）SQL 验证；返回 SQL 行（跳过时为 `None`）。
fn verify_environment(
    effective: &cosmic_common::config::EffectiveEnvironment,
) -> Result<Option<Vec<serde_json::Value>>, CosmicError> {
    let auth = AuthSession::new(effective)?;
    OnlineMetadata::new(&auth, &effective.domain).fetch_form(VERIFY_FORM)?;

    let Some(sql_api_url) = effective.sql_api_url.as_deref() else {
        return Ok(None);
    };
    guard_read_only(VERIFY_SQL)?;
    let sql_client = CosmicSqlClient::new(&auth, &effective.domain, sql_api_url);
    let result = sql_client.query(VERIFY_DB_ROUTE, VERIFY_SQL)?;
    Ok(Some(result.rows))
}
