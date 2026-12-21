//! 元数据命令：远程表单/实体与本地元数据文件，统一输出 JSON 文档或原始 XML。

use std::fs;

use serde_json::json;

use cosmic_common::auth::AuthSession;
use cosmic_common::error::CosmicError;
use cosmic_common::fsutil::strip_utf8_bom;
use cosmic_common::paths;
use cosmic_common::sql_client::SqlApiClient;
use cosmic_common::utils::{is_valid_entity_id, is_valid_metadata_key};
use cosmic_metadata::online::{FetchedXml, OnlineMetadata};
use cosmic_metadata::unified::{self, MetaSource};
use cosmic_sql::{CosmicSqlClient, guard_read_only};

use crate::cli::{Cli, EntityArgs, FormArgs, FormatArg, LocalFileArgs, MetadataAction};
use crate::context::{
    EnvContext, OutputBody, RunOutput, Runtime, Setup, display_path, resolve_environment,
    write_bytes,
};

/// `metadata` 命令入口。
pub fn run(runtime: Runtime, cli: &Cli, action: MetadataAction) -> Result<RunOutput, CosmicError> {
    match action {
        MetadataAction::Form(args) => form(runtime, cli, args),
        MetadataAction::Entity(args) => entity(runtime, cli, args),
        MetadataAction::Local(args) => local(runtime, cli, args),
    }
}

fn form(runtime: Runtime, cli: &Cli, args: FormArgs) -> Result<RunOutput, CosmicError> {
    if args.summary && args.format == FormatArg::Xml {
        return Err(summary_format_conflict());
    }
    require_remote_target(cli)?;
    let setup = Setup::load(runtime, cli, true)?;
    let ctx = resolve_env(cli, &setup)?;
    let auth = ctx.attach(AuthSession::new(&ctx.effective))?;
    let online = OnlineMetadata::new(&auth, &ctx.effective.domain);

    let fetched = ctx.attach(online.fetch_form(&args.form))?;
    if args.format == FormatArg::Xml {
        return direct_output(cli, fetched.bytes, "xml", Some(&ctx));
    }

    let form_content = decode_xml(&fetched.bytes, "表单")?;
    let entity_id = unified::form_entity_id(&form_content)?.ok_or_else(|| {
        CosmicError::new(
            "METADATA_NOT_FOUND",
            format!(
                "表单元数据 {} 缺少 EntityId，无法解析实体元数据标识",
                args.form
            ),
        )
        .with_details(json!({ "form": args.form }))
        .with_hint("确认表单已完成实体绑定，或改用 --format xml 查看原始表单元数据。")
    })?;
    let (entity_key, fetched_entity) = fetch_form_entity(&ctx, &auth, &online, &entity_id)?;
    let entity_content = decode_xml(&fetched_entity.bytes, "实体")?;

    let document = unified::convert(&[
        MetaSource {
            path: format!("metadata/forms/{}.xml", args.form),
            content: form_content,
        },
        MetaSource {
            path: format!("metadata/entities/{entity_key}.xml"),
            content: entity_content,
        },
    ])?;
    let data = if args.summary {
        unified::summarize(&document)
    } else {
        document
    };
    Ok(RunOutput::json(data).with_env(&ctx))
}

/// 获取表单根 `EntityId` 对应的实体元数据。
///
/// `getEntityMetadata` 在线端点只接受元数据 Key/Number，而表单根 `EntityId`
/// 是内部 Id；直接请求失败时按设计文档用 `sys.meta` 反查 `t_meta_entitydesign.fnumber`。
fn fetch_form_entity(
    ctx: &EnvContext,
    auth: &AuthSession,
    online: &OnlineMetadata<'_>,
    entity_id: &str,
) -> Result<(String, FetchedXml), CosmicError> {
    if is_valid_metadata_key(entity_id) {
        match ctx.attach(online.fetch_entity(entity_id)) {
            Ok(fetched) => return Ok((entity_id.to_string(), fetched)),
            Err(err) if !is_valid_entity_id(entity_id) => return Err(err),
            Err(err) => {
                let Some(sql_api_url) = ctx
                    .effective
                    .sql_api_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                else {
                    return Err(err);
                };
                return fetch_entity_by_id(ctx, auth, online, entity_id, sql_api_url);
            }
        }
    }
    if !is_valid_entity_id(entity_id) {
        return ctx
            .attach(online.fetch_entity(entity_id))
            .map(|fetched| (entity_id.to_string(), fetched));
    }
    let Some(sql_api_url) = ctx
        .effective
        .sql_api_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return ctx
            .attach(online.fetch_entity(entity_id))
            .map(|fetched| (entity_id.to_string(), fetched));
    };
    fetch_entity_by_id(ctx, auth, online, entity_id, sql_api_url)
}

fn fetch_entity_by_id(
    ctx: &EnvContext,
    auth: &AuthSession,
    online: &OnlineMetadata<'_>,
    entity_id: &str,
    sql_api_url: &str,
) -> Result<(String, FetchedXml), CosmicError> {
    let sql = format!(
        "SELECT fnumber FROM t_meta_entitydesign WHERE fid = '{}';",
        entity_id
    );
    guard_read_only(&sql)?;
    let client = CosmicSqlClient::new(auth, &ctx.effective.domain, sql_api_url);
    let rows = ctx.attach(client.query_rows("sys.meta", &sql))?;
    let entity_number = rows.iter().find_map(|row| {
        row.get("fnumber")
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    });
    match entity_number {
        Some(number) => {
            let fetched = ctx.attach(online.fetch_entity(&number))?;
            Ok((number, fetched))
        }
        None => ctx
            .attach(online.fetch_entity(entity_id))
            .map(|fetched| (entity_id.to_string(), fetched)),
    }
}

fn entity(runtime: Runtime, cli: &Cli, args: EntityArgs) -> Result<RunOutput, CosmicError> {
    if args.summary && args.format == FormatArg::Xml {
        return Err(summary_format_conflict());
    }
    require_remote_target(cli)?;
    let setup = Setup::load(runtime, cli, true)?;
    let ctx = resolve_env(cli, &setup)?;
    let auth = ctx.attach(AuthSession::new(&ctx.effective))?;
    let online = OnlineMetadata::new(&auth, &ctx.effective.domain);

    let fetched = ctx.attach(online.fetch_entity(&args.entity))?;
    if args.format == FormatArg::Xml {
        return direct_output(cli, fetched.bytes, "xml", Some(&ctx));
    }

    let content = decode_xml(&fetched.bytes, "实体")?;
    let document = unified::convert(&[MetaSource {
        path: format!("metadata/entities/{}.xml", args.entity),
        content,
    }])?;
    let data = if args.summary {
        unified::summarize(&document)
    } else {
        document
    };
    Ok(RunOutput::json(data).with_env(&ctx))
}

fn local(runtime: Runtime, cli: &Cli, args: LocalFileArgs) -> Result<RunOutput, CosmicError> {
    if args.summary && args.format == FormatArg::Xml {
        return Err(summary_format_conflict());
    }
    let setup = Setup::load(runtime, cli, false)?;
    let path = paths::absolute(args.file);
    let bytes = fs::read(&path).map_err(|err| {
        CosmicError::new(
            "LOCAL_FILE_READ_FAILED",
            format!("无法读取元数据文件 {}：{err}", display_path(&path)),
        )
        .with_details(json!({ "path": display_path(&path) }))
        .with_hint("检查 --file 路径是否存在且可读。")
    })?;
    if args.format == FormatArg::Xml {
        return direct_output(cli, bytes, "xml", None);
    }

    let content = String::from_utf8(strip_utf8_bom(&bytes).to_vec()).map_err(|err| {
        CosmicError::new(
            "RESPONSE_INVALID_XML",
            format!("本地元数据文件不是合法 UTF-8：{}", display_path(&path)),
        )
        .with_details(json!({
            "path": display_path(&path),
            "error": err.to_string(),
        }))
    })?;
    let document = unified::convert(&[MetaSource {
        path: display_path(&path),
        content,
    }])?;
    setup.reporter.debug(
        "metadata.local",
        &format!("path={} bytes={}", display_path(&path), bytes.len()),
    );
    let data = if args.summary {
        unified::summarize(&document)
    } else {
        document
    };
    Ok(RunOutput::json(data))
}

fn summary_format_conflict() -> CosmicError {
    CosmicError::new(
        "FORMAT_CONFLICT",
        "--summary 仅支持 JSON 输出，不能与 --format xml 同时使用",
    )
    .with_hint("移除 --summary，或改用 --format json。")
}

fn require_remote_target(cli: &Cli) -> Result<(), CosmicError> {
    let has_env = cli
        .env
        .as_deref()
        .map(str::trim)
        .is_some_and(|value| !value.is_empty());
    if has_env || cli.workspace.is_some() {
        return Ok(());
    }
    Err(CosmicError::new(
        "INVALID_ARGUMENT",
        "远程元数据命令需要 --env 或 --workspace",
    )
    .with_hint("传入 `--env <id>` 或绑定工作区后重试。"))
}

fn resolve_env(cli: &Cli, setup: &Setup) -> Result<EnvContext, CosmicError> {
    let bundle = setup.bundle()?;
    resolve_environment(cli, bundle, &setup.runtime.tool_dir, false)
}

fn decode_xml(bytes: &[u8], label: &str) -> Result<String, CosmicError> {
    String::from_utf8(strip_utf8_bom(bytes).to_vec()).map_err(|err| {
        CosmicError::new(
            "RESPONSE_INVALID_XML",
            format!("{label}元数据响应不是合法 UTF-8：{err}"),
        )
        .with_details(json!({ "error": err.to_string() }))
    })
}

fn direct_output(
    cli: &Cli,
    bytes: Vec<u8>,
    format: &'static str,
    ctx: Option<&EnvContext>,
) -> Result<RunOutput, CosmicError> {
    match cli.output.as_deref() {
        Some(path) => {
            let absolute = paths::absolute(path.to_path_buf());
            write_bytes(&absolute, &bytes)?;
            let mut output = RunOutput::json(json!({
                "output": display_path(&absolute),
                "bytes": bytes.len(),
                "format": format,
            }));
            output.output_written = true;
            if let Some(ctx) = ctx {
                output = output.with_env(ctx);
            }
            Ok(output)
        }
        None => Ok(RunOutput {
            body: OutputBody::Raw(bytes),
            env: ctx.map(|ctx| ctx.env_id.clone()),
            exit_code: 0,
            output_written: false,
        }),
    }
}
