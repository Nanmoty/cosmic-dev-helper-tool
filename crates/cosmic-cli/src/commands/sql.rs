//! SQL 命令：只读守卫、自定义查询、表结构查询与预置查询。

use std::fs;

use serde_json::{Value, json};

use cosmic_common::CosmicError;
use cosmic_common::auth::AuthSession;
use cosmic_common::error::Warning;
use cosmic_common::paths;
use cosmic_common::utils::{is_valid_db_route, truncate_for_log};
use cosmic_sql::{CosmicSqlClient, SqlDialect, build_columns_query, guard_read_only, with_retry};

use crate::cli::{Cli, DialectArg, SqlAction, SqlColumnsArgs, SqlPresetArgs, SqlQueryArgs};
use crate::context::{EnvContext, RunOutput, Runtime, Setup, display_path, resolve_environment};

/// `sql` 命令入口。
pub fn run(runtime: Runtime, cli: &Cli, action: SqlAction) -> Result<RunOutput, CosmicError> {
    match action {
        SqlAction::Query(args) => query(runtime, cli, args),
        SqlAction::Columns(args) => columns(runtime, cli, args),
        SqlAction::Preset(args) => preset(runtime, cli, args),
    }
}

fn query(runtime: Runtime, cli: &Cli, args: SqlQueryArgs) -> Result<RunOutput, CosmicError> {
    if args.max_rows == Some(0) {
        return Err(
            CosmicError::new("INVALID_ARGUMENT", "--max-rows 必须大于 0")
                .with_details(json!({ "maxRows": 0 })),
        );
    }
    let sql_text = read_sql(&args)?;
    let db_route = args.db_route.trim();
    validate_db_route(db_route)?;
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
    let mut result = ctx.attach(with_retry(
        args.retry,
        || client.query(db_route, &sql_text),
        |attempt, max_retries, err| {
            report_retry(&setup, attempt, max_retries, err);
        },
    ))?;
    let mut truncated = None;
    if let Some(max_rows) = args.max_rows
        && result.row_count > max_rows
    {
        let total = result.row_count;
        result.rows.truncate(max_rows);
        result.row_count = max_rows;
        truncated = Some(total);
    }
    let mut data = serde_json::to_value(&result)
        .map_err(|err| CosmicError::internal(format!("序列化 SQL 结果失败：{err}")))?;
    if let Some(total) = truncated {
        if let Some(object) = data.as_object_mut() {
            object.insert("truncated".into(), Value::Bool(true));
            object.insert("totalRowCount".into(), json!(total));
        }
        setup.reporter.warning(
            &Warning::new(
                "SQL_ROWS_TRUNCATED",
                format!(
                    "结果共 {total} 行，已按 --max-rows 截断为 {} 行",
                    result.row_count
                ),
            )
            .with_details(json!({ "returned": result.row_count, "total": total })),
        );
    }
    Ok(RunOutput::json(data).with_env(&ctx))
}

fn columns(runtime: Runtime, cli: &Cli, args: SqlColumnsArgs) -> Result<RunOutput, CosmicError> {
    let db_route = args.db_route.trim();
    validate_db_route(db_route)?;
    let dialect = match args.dialect {
        DialectArg::Mysql => SqlDialect::Mysql,
        DialectArg::Oracle => SqlDialect::Oracle,
        DialectArg::Postgres => SqlDialect::Postgres,
        DialectArg::SqlServer => SqlDialect::SqlServer,
        DialectArg::Dm => SqlDialect::Dm,
    };
    let sql_text = build_columns_query(dialect, &args.table, args.schema.as_deref())?;
    guard_read_only(&sql_text)?;

    let setup = Setup::load(runtime, cli, true)?;
    let (ctx, auth, sql_api_url) = remote_client(&setup, cli)?;
    setup.reporter.debug(
        "sql.columns",
        &format!(
            "dbRoute={db_route} dialect={} table={} sql={}",
            dialect.as_str(),
            args.table.trim(),
            truncate_for_log(&sql_text)
        ),
    );

    let client = CosmicSqlClient::new(&auth, &ctx.effective.domain, &sql_api_url);
    let result = ctx.attach(with_retry(
        args.retry,
        || client.query(db_route, &sql_text),
        |attempt, max_retries, err| {
            report_retry(&setup, attempt, max_retries, err);
        },
    ))?;
    let column_count = result.row_count;
    let mut data = serde_json::to_value(&result)
        .map_err(|err| CosmicError::internal(format!("序列化表结构结果失败：{err}")))?;
    if let Some(object) = data.as_object_mut() {
        object.insert("dialect".into(), json!(dialect.as_str()));
        object.insert("table".into(), json!(args.table.trim()));
        if let Some(schema) = args
            .schema
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            object.insert("schema".into(), json!(schema));
        }
        object.insert("columnCount".into(), json!(column_count));
    }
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
    let result = ctx.attach(with_retry(
        args.retry,
        || client.preset(&args.query_type, &args.keyword),
        |attempt, max_retries, err| {
            report_retry(&setup, attempt, max_retries, err);
        },
    ))?;
    let data = serde_json::to_value(result)
        .map_err(|err| CosmicError::internal(format!("序列化预置 SQL 结果失败：{err}")))?;
    Ok(RunOutput::json(data).with_env(&ctx))
}

fn validate_db_route(db_route: &str) -> Result<(), CosmicError> {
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
    Ok(())
}

fn report_retry(setup: &Setup, attempt: u32, max_retries: u32, err: &CosmicError) {
    setup.reporter.warning(
        &Warning::new(
            "SQL_RETRY",
            format!("瞬时错误 {}，正在重试（{attempt}/{max_retries}）", err.code),
        )
        .with_details(json!({
            "attempt": attempt,
            "maxAttempts": max_retries,
            "errorCode": err.code,
        })),
    );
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
