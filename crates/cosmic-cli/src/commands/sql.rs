//! SQL 命令：只读守卫、自定义查询与预置查询。

use std::fs;

use serde_json::json;

use cosmic_common::CosmicError;
use cosmic_common::auth::AuthSession;
use cosmic_common::paths;
use cosmic_common::utils::{is_valid_db_route, truncate_for_log};
use cosmic_sql::{CosmicSqlClient, guard_read_only};

use crate::cli::{Cli, SqlAction, SqlPresetArgs, SqlQueryArgs};
use crate::context::{EnvContext, RunOutput, Runtime, Setup, display_path, resolve_environment};

/// `sql` 命令入口。
pub fn run(runtime: Runtime, cli: &Cli, action: SqlAction) -> Result<RunOutput, CosmicError> {
    match action {
        SqlAction::Query(args) => query(runtime, cli, args),
        SqlAction::Preset(args) => preset(runtime, cli, args),
    }
}

fn query(runtime: Runtime, cli: &Cli, args: SqlQueryArgs) -> Result<RunOutput, CosmicError> {
    let sql_text = read_sql(&args)?;
    let db_route = args.db_route.trim();
    if db_route.is_empty() {
        return Err(CosmicError::new(
            "DB_ROUTE_REQUIRED",
            "未提供 dbRoute；SQL 工具不会自动推断。",
        )
        .with_hint("从实体元数据的 dbRoute 字段获取路由后，通过 --db-route 传入。"));
    }
    if !is_valid_db_route(db_route) {
        return Err(
            CosmicError::new("INVALID_DB_ROUTE", format!("dbRoute 非法：{db_route}"))
                .with_details(json!({ "dbRoute": db_route })),
        );
    }
    let report = guard_read_only(&sql_text)?;

    if args.dry_run {
        Setup::load(runtime, cli, false)?;
        return Ok(RunOutput::json(json!({
            "allowed": true,
            "normalizedFirstKeyword": report.normalized_first_keyword,
            "dbRoute": db_route,
        })));
    }

    let setup = Setup::load(runtime, cli, true)?;
    let (ctx, auth, sql_api_url) = remote_client(&setup, cli)?;
    setup.reporter.debug(
        "sql",
        &format!("dbRoute={db_route} sql={}", truncate_for_log(&sql_text)),
    );

    let client = CosmicSqlClient::new(&auth, &ctx.effective.domain, &sql_api_url);
    let result = ctx.attach(client.query(db_route, &sql_text))?;
    let data = serde_json::to_value(result)
        .map_err(|err| CosmicError::internal(format!("序列化 SQL 结果失败：{err}")))?;
    Ok(RunOutput::json(data).with_env(&ctx))
}

fn preset(runtime: Runtime, cli: &Cli, args: SqlPresetArgs) -> Result<RunOutput, CosmicError> {
    let setup = Setup::load(runtime, cli, true)?;
    let (ctx, auth, sql_api_url) = remote_client(&setup, cli)?;
    setup.reporter.debug(
        "sql.preset",
        &format!("type={} keyword={}", args.query_type, args.keyword),
    );

    let client = CosmicSqlClient::new(&auth, &ctx.effective.domain, &sql_api_url);
    let result = ctx.attach(client.preset(&args.query_type, &args.keyword))?;
    let data = serde_json::to_value(result)
        .map_err(|err| CosmicError::internal(format!("序列化预置 SQL 结果失败：{err}")))?;
    Ok(RunOutput::json(data).with_env(&ctx))
}

fn remote_client(
    setup: &Setup,
    cli: &Cli,
) -> Result<(EnvContext, AuthSession, String), CosmicError> {
    let bundle = setup.bundle()?;
    let ctx = resolve_environment(cli, bundle, &setup.runtime.tool_dir, false)?;
    let sql_api_url = ctx.effective.sql_api_url.clone().ok_or_else(|| {
        CosmicError::new(
            "SQL_API_URL_MISSING",
            format!("环境 {} 未配置 sql_api_url", ctx.env_id),
        )
        .with_details(json!({ "env": ctx.env_id }))
        .with_hint("在 environments.json 或 env add --sql-api-url 中配置 SQL API 路径。")
    })?;
    let auth = ctx.attach(AuthSession::new(&ctx.effective))?;
    Ok((ctx, auth, sql_api_url))
}

fn read_sql(args: &SqlQueryArgs) -> Result<String, CosmicError> {
    match (&args.sql, &args.file) {
        (Some(_), Some(_)) => Err(CosmicError::new(
            "SQL_INPUT_CONFLICT",
            "--sql 与 --file 不能同时提供",
        )),
        (None, None) => Err(CosmicError::new(
            "SQL_INPUT_REQUIRED",
            "必须提供 --sql 或 --file",
        )),
        (Some(sql), None) => Ok(sql.clone()),
        (None, Some(path)) => {
            let absolute = paths::absolute(path.to_path_buf());
            let bytes = fs::read(&absolute).map_err(|err| {
                CosmicError::new(
                    "SQL_FILE_READ_FAILED",
                    format!("无法读取 SQL 文件 {}：{err}", display_path(&absolute)),
                )
                .with_details(json!({ "path": display_path(&absolute) }))
            })?;
            String::from_utf8(bytes).map_err(|_| {
                CosmicError::new(
                    "SQL_FILE_READ_FAILED",
                    format!("SQL 文件不是合法 UTF-8：{}", display_path(&absolute)),
                )
                .with_details(json!({ "path": display_path(&absolute) }))
            })
        }
    }
}
