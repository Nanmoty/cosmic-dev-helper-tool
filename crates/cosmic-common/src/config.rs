//! 配置模型、校验、环境选择与写回。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::error::{CosmicError, Warning};
use crate::fsutil::{self, ConfigWriter};
use crate::paths::{self, ConfigFiles};
use crate::utils;

/// 全局配置（`config/config.json`）。
///
/// 未知字段被忽略；空字符串与 `null` 在继承时视为“无有效值”。
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct GlobalConfig {
    /// 登录用户。
    pub user: Option<String>,
    /// 应用 ID。
    #[serde(rename = "appId")]
    pub app_id: Option<String>,
    /// 应用密钥。
    #[serde(rename = "appSecret")]
    pub app_secret: Option<String>,
    /// 本地 token 有效期上限（秒）。
    #[serde(rename = "tokenExpireSeconds")]
    pub token_expire_seconds: Option<i64>,
    /// 默认环境 id。
    #[serde(rename = "defaultEnv")]
    pub default_env: Option<String>,
    /// Lib 扫描线程数；0 表示自动。
    pub threads: Option<i64>,
    /// 单次 HTTP 请求超时（秒）。
    #[serde(rename = "httpTimeoutSeconds")]
    pub http_timeout_seconds: Option<i64>,
    /// Java 可执行文件。
    #[serde(rename = "javaPath")]
    pub java_path: Option<String>,
    /// CFR jar 路径。
    #[serde(rename = "cfrJar")]
    pub cfr_jar: Option<String>,
    /// 嵌套 jar 最大深度。
    #[serde(rename = "maxNestedJarDepth")]
    pub max_nested_jar_depth: Option<i64>,
}

impl GlobalConfig {
    /// 本地 token 有效期，默认 7200 秒。
    pub fn token_expire_seconds(&self) -> i64 {
        self.token_expire_seconds.unwrap_or(7200)
    }

    /// Java 路径，默认 `java`。
    pub fn java_path(&self) -> String {
        self.java_path
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or("java")
            .to_string()
    }

    /// 外部 CFR jar 配置；未配置时使用内置 CFR。
    pub fn cfr_jar(&self) -> Option<&str> {
        self.cfr_jar
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }

    /// 嵌套 jar 深度，默认 3。
    pub fn max_nested_jar_depth(&self) -> usize {
        self.max_nested_jar_depth.unwrap_or(3) as usize
    }
}

/// 单个环境配置（`environments.json` 的元素）。
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct EnvironmentConfig {
    /// 环境唯一标识。
    pub id: String,
    /// 环境名称。
    pub name: Option<String>,
    /// 苍穹访问地址（必须包含 `/ierp`）。
    pub domain: Option<String>,
    /// SQL API 路径。
    #[serde(rename = "sql_api_url")]
    pub sql_api_url: Option<String>,
    /// 登录用户（覆盖全局）。
    pub user: Option<String>,
    /// 应用 ID（覆盖全局）。
    #[serde(rename = "appId")]
    pub app_id: Option<String>,
    /// 应用密钥（覆盖全局）。
    #[serde(rename = "appSecret")]
    pub app_secret: Option<String>,
    /// 租户 ID（仅环境级，必填）。
    pub tenantid: Option<String>,
    /// 账套 ID（仅环境级，必填）。
    #[serde(rename = "accountId")]
    pub account_id: Option<String>,
    /// SDK/JAR 根目录。
    #[serde(rename = "lib_dir")]
    pub lib_dir: Option<String>,
}

impl EnvironmentConfig {
    /// 非空字段取值。
    fn field(value: &Option<String>) -> Option<&str> {
        value.as_deref().filter(|text| !text.trim().is_empty())
    }

    /// 名称（已校验非空）。
    pub fn name_str(&self) -> &str {
        Self::field(&self.name).unwrap_or("")
    }

    /// 域（已校验非空）。
    pub fn domain_str(&self) -> &str {
        Self::field(&self.domain).unwrap_or("")
    }

    /// 租户 id（已校验非空）。
    pub fn tenantid_str(&self) -> &str {
        Self::field(&self.tenantid).unwrap_or("")
    }

    /// 账套 id（已校验非空）。
    pub fn account_id_str(&self) -> &str {
        Self::field(&self.account_id).unwrap_or("")
    }

    /// 序列化为写回用的 JSON 对象（保留字段顺序，省略缺失项）。
    pub fn to_json_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("id".to_string(), Value::String(self.id.clone()));
        insert_opt(&mut map, "name", &self.name);
        insert_opt(&mut map, "domain", &self.domain);
        insert_opt(&mut map, "sql_api_url", &self.sql_api_url);
        insert_opt(&mut map, "user", &self.user);
        insert_opt(&mut map, "appId", &self.app_id);
        insert_opt(&mut map, "appSecret", &self.app_secret);
        insert_opt(&mut map, "tenantid", &self.tenantid);
        insert_opt(&mut map, "accountId", &self.account_id);
        insert_opt(&mut map, "lib_dir", &self.lib_dir);
        Value::Object(map)
    }
}

fn insert_opt(map: &mut Map<String, Value>, key: &str, value: &Option<String>) {
    if let Some(value) = value {
        map.insert(key.to_string(), Value::String(value.clone()));
    }
}

/// 工作区注册表条目（`workspaces-registry.json` 的元素）。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct WorkspaceBinding {
    /// 对应环境 id。
    pub id: String,
    /// 项目级工作区绝对路径。
    pub path: Option<String>,
}

impl WorkspaceBinding {
    /// 序列化为写回用的 JSON 对象。
    pub fn to_json_value(&self) -> Value {
        json!({ "id": self.id, "path": self.path })
    }
}

/// 加载后的配置集合。
#[derive(Clone)]
pub struct ConfigBundle {
    /// 全局配置。
    pub global: GlobalConfig,
    /// 环境列表。
    pub environments: Vec<EnvironmentConfig>,
    /// 工作区注册表。
    pub registry: Vec<WorkspaceBinding>,
    /// 配置路径。
    pub files: ConfigFiles,
    /// 加载阶段产生的告警（如非回环 HTTP）。
    pub warnings: Vec<Warning>,
}

impl ConfigBundle {
    /// 按 id 查找环境。
    pub fn environment(&self, id: &str) -> Option<&EnvironmentConfig> {
        self.environments.iter().find(|env| env.id == id)
    }
}

/// 最终生效的环境配置（全局继承 + 运行时覆盖后）。
///
/// 故意不实现 `Debug`，避免密钥被意外打印。
#[derive(Clone)]
pub struct EffectiveEnvironment {
    /// 环境 id。
    pub id: String,
    /// 环境名称。
    pub name: String,
    /// 访问地址（已去掉尾部 `/`）。
    pub domain: String,
    /// 租户 id。
    pub tenantid: String,
    /// 账套 id。
    pub account_id: String,
    /// SQL API 路径。
    pub sql_api_url: Option<String>,
    /// JAR 目录。
    pub lib_dir: Option<String>,
    /// 登录用户。
    pub user: String,
    /// 应用 ID。
    pub app_id: String,
    /// 应用密钥。
    pub app_secret: String,
    /// 本地 token 有效期。
    pub token_expire_seconds: i64,
    /// 扫描线程数。
    pub threads: usize,
    /// HTTP 超时（秒）。
    pub http_timeout_seconds: u64,
    /// Java 可执行文件。
    pub java_path: String,
    /// 外部 CFR jar 绝对路径；`None` 表示使用 exe 内置 CFR。
    pub cfr_jar: Option<PathBuf>,
    /// 嵌套 jar 最大深度。
    pub max_nested_jar_depth: usize,
}

/// 加载三份配置并校验。
pub fn load_config_bundle(files: ConfigFiles) -> Result<ConfigBundle, CosmicError> {
    let global_value = fsutil::read_json_value(&files.config)?.ok_or_else(|| {
        CosmicError::new(
            "CONFIG_NOT_FOUND",
            format!("配置文件为空或不存在：{}", files.config.display()),
        )
    })?;
    if !global_value.is_object() {
        return Err(CosmicError::new(
            "CONFIG_INVALID_JSON",
            format!(
                "config.json 顶层必须是 JSON 对象：{}",
                files.config.display()
            ),
        ));
    }
    let global: GlobalConfig = serde_json::from_value(global_value).map_err(|err| {
        CosmicError::new(
            "CONFIG_INVALID_JSON",
            format!("config.json 字段类型错误：{err}"),
        )
        .with_details(json!({ "path": files.config.display().to_string() }))
    })?;
    validate_global(&global)?;

    let environments = load_environments(&files.environments)?;
    let registry = load_registry(&files.registry)?;
    let mut warnings = Vec::new();
    for (index, environment) in environments.iter().enumerate() {
        if environments[..index]
            .iter()
            .any(|previous| previous.id == environment.id)
        {
            return Err(CosmicError::new(
                "CONFIG_DUPLICATE_ID",
                format!("environments.json 存在重复环境 id：{}", environment.id),
            )
            .with_details(json!({ "id": environment.id, "index": index })));
        }
        validate_environment(environment, index, &mut warnings)?;
    }
    Ok(ConfigBundle {
        global,
        environments,
        registry,
        files,
        warnings,
    })
}

fn load_environments(path: &Path) -> Result<Vec<EnvironmentConfig>, CosmicError> {
    let Some(value) = fsutil::read_json_value(path)? else {
        return Ok(Vec::new());
    };
    let Value::Array(items) = value else {
        return Err(CosmicError::new(
            "CONFIG_INVALID_JSON",
            format!("environments.json 顶层必须是 JSON 数组：{}", path.display()),
        ));
    };
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        let environment: EnvironmentConfig = serde_json::from_value(item).map_err(|err| {
            CosmicError::new(
                "CONFIG_INVALID_JSON",
                format!("environments.json 条目类型错误：{err}"),
            )
            .with_details(json!({ "path": path.display().to_string() }))
        })?;
        result.push(environment);
    }
    Ok(result)
}

fn load_registry(path: &Path) -> Result<Vec<WorkspaceBinding>, CosmicError> {
    let Some(value) = fsutil::read_json_value(path)? else {
        return Ok(Vec::new());
    };
    let Value::Array(items) = value else {
        return Err(CosmicError::new(
            "CONFIG_INVALID_JSON",
            format!(
                "workspaces-registry.json 顶层必须是 JSON 数组：{}",
                path.display()
            ),
        ));
    };
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        let binding: WorkspaceBinding = serde_json::from_value(item).map_err(|err| {
            CosmicError::new(
                "CONFIG_INVALID_JSON",
                format!("workspaces-registry.json 条目类型错误：{err}"),
            )
            .with_details(json!({ "path": path.display().to_string() }))
        })?;
        result.push(binding);
    }
    Ok(result)
}

/// 校验全局配置。
///
/// `user`/`appId`/`appSecret` 允许为空：环境级配置可以覆盖，
/// 最终由 [`effective_environment`] 在继承后校验是否缺失。
pub fn validate_global(global: &GlobalConfig) -> Result<(), CosmicError> {
    if let Some(ttl) = global.token_expire_seconds
        && !(1..=86400).contains(&ttl)
    {
        return Err(CosmicError::new(
            "CONFIG_INVALID_TOKEN_TTL",
            format!("tokenExpireSeconds 必须在 1..86400 之间，当前为 {ttl}"),
        ));
    }
    if let Some(threads) = global.threads
        && !(0..=64).contains(&threads)
    {
        return Err(CosmicError::new(
            "CONFIG_INVALID_THREADS",
            format!("threads 必须在 0..64 之间，当前为 {threads}"),
        ));
    }
    if let Some(timeout) = global.http_timeout_seconds
        && !(1..=600).contains(&timeout)
    {
        return Err(CosmicError::new(
            "CONFIG_INVALID_TIMEOUT",
            format!("httpTimeoutSeconds 必须在 1..600 之间，当前为 {timeout}"),
        ));
    }
    if let Some(depth) = global.max_nested_jar_depth
        && !(0..=8).contains(&depth)
    {
        return Err(CosmicError::new(
            "CONFIG_INVALID_NESTED_DEPTH",
            format!("maxNestedJarDepth 必须在 0..8 之间，当前为 {depth}"),
        ));
    }
    Ok(())
}

/// 校验单个环境（供 `env add` 在写回前复用）。
pub fn validate_environment(
    environment: &EnvironmentConfig,
    index: usize,
    warnings: &mut Vec<Warning>,
) -> Result<(), CosmicError> {
    if environment.id.trim().is_empty() {
        return Err(CosmicError::new(
            "CONFIG_MISSING_FIELD",
            format!("environments.json 第 {} 项缺少 id", index + 1),
        ));
    }
    if !utils::is_valid_env_id(&environment.id) {
        return Err(CosmicError::new(
            "CONFIG_INVALID_ENV_ID",
            format!("环境 id 非法：{}", environment.id),
        )
        .with_details(json!({ "id": environment.id })));
    }
    for (field, value) in [
        ("name", EnvironmentConfig::field(&environment.name)),
        ("domain", EnvironmentConfig::field(&environment.domain)),
        (
            "accountId",
            EnvironmentConfig::field(&environment.account_id),
        ),
    ] {
        if value.is_none() {
            return Err(CosmicError::new(
                "CONFIG_MISSING_FIELD",
                format!("环境 {} 缺少必填字段：{field}", environment.id),
            )
            .with_details(json!({ "env": environment.id, "field": field })));
        }
    }
    let Some(tenantid) = EnvironmentConfig::field(&environment.tenantid) else {
        return Err(CosmicError::new(
            "TENANTID_REQUIRED",
            format!("环境 {} 必须配置 tenantid", environment.id),
        )
        .with_details(json!({ "env": environment.id })));
    };
    if !utils::is_valid_tenant_id(tenantid) {
        return Err(CosmicError::new(
            "CONFIG_INVALID_TENANT",
            format!("环境 {} 的 tenantid 非法：{tenantid}", environment.id),
        ));
    }
    let account_id = EnvironmentConfig::field(&environment.account_id).unwrap_or("");
    if !utils::is_valid_account_id(account_id) {
        return Err(CosmicError::new(
            "CONFIG_INVALID_ACCOUNT",
            format!("环境 {} 的 accountId 非法：{account_id}", environment.id),
        ));
    }
    let domain = EnvironmentConfig::field(&environment.domain)
        .unwrap_or("")
        .trim_end_matches('/');
    let url = reqwest::Url::parse(domain).map_err(|err| {
        CosmicError::new(
            "CONFIG_INVALID_DOMAIN",
            format!("环境 {} 的 domain 非法：{err}", environment.id),
        )
    })?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(CosmicError::new(
            "CONFIG_INVALID_DOMAIN",
            format!("环境 {} 的 domain 必须是 http/https 地址", environment.id),
        ));
    }
    if !url.path().contains("/ierp") {
        return Err(CosmicError::new(
            "CONFIG_INVALID_DOMAIN",
            format!("环境 {} 的 domain 必须包含 /ierp 上下文", environment.id),
        ));
    }
    if url.scheme() == "http" && !is_loopback_host(url.host_str().unwrap_or("")) {
        warnings.push(
            Warning::new(
                "INSECURE_HTTP",
                format!("环境 {} 使用非回环 HTTP，存在明文传输风险", environment.id),
            )
            .with_details(json!({
                "env": environment.id,
                "domain": domain,
            })),
        );
    }
    if let Some(sql_api_url) = EnvironmentConfig::field(&environment.sql_api_url)
        && (!sql_api_url.starts_with('/')
            || sql_api_url
                .chars()
                .any(|c| c.is_whitespace() || c == '\r' || c == '\n'))
    {
        return Err(CosmicError::new(
            "CONFIG_INVALID_SQL_URL",
            format!(
                "环境 {} 的 sql_api_url 必须以 / 开头且不含空白",
                environment.id
            ),
        )
        .with_details(json!({ "env": environment.id })));
    }
    Ok(())
}

fn is_loopback_host(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']);
    host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "::1"
        || host.starts_with("127.")
}

/// 环境摘要列表，用于 `WORKSPACE_NOT_BOUND` 等错误详情。
pub fn environment_summaries(environments: &[EnvironmentConfig]) -> Value {
    Value::Array(
        environments
            .iter()
            .map(|environment| {
                json!({
                    "id": environment.id,
                    "name": environment.name,
                    "domain": environment.domain,
                    "tenantid": environment.tenantid,
                })
            })
            .collect(),
    )
}

/// 选择当前环境。
///
/// 优先级：显式 `--env` → `COSMIC_ENV` → workspace 注册表反查 →
/// `config.defaultEnv` → 唯一环境 → `ENV_NOT_SELECTED`。
pub fn select_environment(
    bundle: &ConfigBundle,
    cli_env: Option<&str>,
    env_var: Option<&str>,
    workspace: Option<&Path>,
) -> Result<String, CosmicError> {
    if bundle.environments.is_empty() {
        return Err(
            CosmicError::new("ENV_EMPTY", "environments.json 为空，请先添加环境配置")
                .with_hint("运行 `cosmic env add` 添加环境。"),
        );
    }
    let explicit = cli_env
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| env_var.map(str::trim).filter(|value| !value.is_empty()));
    if let Some(id) = explicit {
        return ensure_environment_exists(bundle, id);
    }
    if let Some(path) = workspace {
        return select_by_workspace(bundle, path);
    }
    if let Some(default_env) = bundle
        .global
        .default_env
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        return ensure_environment_exists(bundle, default_env);
    }
    if bundle.environments.len() == 1 {
        return Ok(bundle.environments[0].id.clone());
    }
    Err(CosmicError::new(
        "ENV_NOT_SELECTED",
        "无法确定使用哪个环境，请通过 --env 指定",
    )
    .with_details(json!({ "environments": environment_summaries(&bundle.environments) })))
}

fn ensure_environment_exists(bundle: &ConfigBundle, id: &str) -> Result<String, CosmicError> {
    if bundle.environment(id).is_some() {
        Ok(id.to_string())
    } else {
        Err(
            CosmicError::new("ENV_NOT_FOUND", format!("环境不存在：{id}")).with_details(
                json!({ "environments": environment_summaries(&bundle.environments) }),
            ),
        )
    }
}

fn select_by_workspace(bundle: &ConfigBundle, workspace: &Path) -> Result<String, CosmicError> {
    let canonical_workspace = canonical_dir(workspace).ok_or_else(|| {
        CosmicError::new(
            "WORKSPACE_NOT_FOUND",
            format!("工作区路径不存在：{}", workspace.display()),
        )
        .with_details(json!({ "workspace": workspace.display().to_string() }))
    })?;
    let mut matches: Vec<String> = Vec::new();
    for binding in &bundle.registry {
        let Some(path) = binding
            .path
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        else {
            continue;
        };
        let Some(canonical) = canonical_dir(Path::new(path)) else {
            continue;
        };
        if canonical == canonical_workspace
            && bundle.environment(&binding.id).is_some()
            && !matches.contains(&binding.id)
        {
            matches.push(binding.id.clone());
        }
    }
    match matches.len() {
        0 => Err(CosmicError::new(
            "WORKSPACE_NOT_BOUND",
            format!("工作区未绑定环境：{}", workspace.display()),
        )
        .with_details(json!({
            "workspace": workspace.display().to_string(),
            "environments": environment_summaries(&bundle.environments),
        }))
        .with_hint(
            "选择已有环境，或运行 `cosmic workspace add --id <envId> --path <path>` 新增绑定。",
        )),
        1 => Ok(matches.remove(0)),
        _ => Err(CosmicError::new(
            "WORKSPACE_AMBIGUOUS",
            format!("工作区匹配到多个环境：{}", workspace.display()),
        )
        .with_details(json!({
            "workspace": workspace.display().to_string(),
            "candidates": matches,
        }))),
    }
}

fn canonical_dir(path: &Path) -> Option<PathBuf> {
    let canonical = fs::canonicalize(path).ok()?;
    if canonical.is_dir() {
        Some(canonical)
    } else {
        None
    }
}

/// 计算最终生效的环境配置。
pub fn effective_environment(
    bundle: &ConfigBundle,
    env_id: &str,
    tool_dir: &Path,
) -> Result<EffectiveEnvironment, CosmicError> {
    let environment = bundle.environment(env_id).ok_or_else(|| {
        CosmicError::new("ENV_NOT_FOUND", format!("环境不存在：{env_id}"))
            .with_details(json!({ "environments": environment_summaries(&bundle.environments) }))
    })?;
    let user = inherit(&environment.user, &bundle.global.user, "user", env_id)?;
    let app_id = inherit(&environment.app_id, &bundle.global.app_id, "appId", env_id)?;
    let app_secret = inherit(
        &environment.app_secret,
        &bundle.global.app_secret,
        "appSecret",
        env_id,
    )?;
    let threads = resolve_threads(&bundle.global)?;
    let http_timeout_seconds = resolve_timeout(&bundle.global)?;
    let cfr_jar = bundle
        .global
        .cfr_jar()
        .map(|value| paths::resolve_against(tool_dir, Path::new(value)));
    Ok(EffectiveEnvironment {
        id: environment.id.clone(),
        name: environment.name_str().to_string(),
        domain: environment.domain_str().trim_end_matches('/').to_string(),
        tenantid: environment.tenantid_str().to_string(),
        account_id: environment.account_id_str().to_string(),
        sql_api_url: EnvironmentConfig::field(&environment.sql_api_url).map(str::to_string),
        lib_dir: EnvironmentConfig::field(&environment.lib_dir).map(str::to_string),
        user,
        app_id,
        app_secret,
        token_expire_seconds: bundle.global.token_expire_seconds(),
        threads,
        http_timeout_seconds,
        java_path: bundle.global.java_path(),
        cfr_jar,
        max_nested_jar_depth: bundle.global.max_nested_jar_depth(),
    })
}

fn inherit(
    environment_value: &Option<String>,
    global_value: &Option<String>,
    field: &str,
    env_id: &str,
) -> Result<String, CosmicError> {
    EnvironmentConfig::field(environment_value)
        .or_else(|| {
            global_value
                .as_deref()
                .filter(|value| !value.trim().is_empty())
        })
        .map(str::to_string)
        .ok_or_else(|| {
            CosmicError::new(
                "CONFIG_MISSING_FIELD",
                format!("环境 {env_id} 与其全局配置都缺少字段：{field}"),
            )
            .with_details(json!({ "env": env_id, "field": field }))
            .with_hint("在 config.json 或 env add 参数中提供该字段。")
        })
}

fn resolve_threads(global: &GlobalConfig) -> Result<usize, CosmicError> {
    let configured = match env::var("COSMIC_THREADS") {
        Ok(value) if !value.trim().is_empty() => value.trim().parse::<i64>().map_err(|_| {
            CosmicError::new(
                "CONFIG_INVALID_THREADS",
                format!("COSMIC_THREADS 不是合法整数：{value}"),
            )
        })?,
        _ => global.threads.unwrap_or(0),
    };
    if !(0..=64).contains(&configured) {
        return Err(CosmicError::new(
            "CONFIG_INVALID_THREADS",
            format!("threads 必须在 0..64 之间，当前为 {configured}"),
        ));
    }
    if configured == 0 {
        let available = std::thread::available_parallelism()
            .map(|value| value.get())
            .unwrap_or(1);
        Ok(available.clamp(1, 8))
    } else {
        Ok(configured as usize)
    }
}

fn resolve_timeout(global: &GlobalConfig) -> Result<u64, CosmicError> {
    let configured = match env::var("COSMIC_HTTP_TIMEOUT") {
        Ok(value) if !value.trim().is_empty() => value.trim().parse::<i64>().map_err(|_| {
            CosmicError::new(
                "CONFIG_INVALID_TIMEOUT",
                format!("COSMIC_HTTP_TIMEOUT 不是合法整数：{value}"),
            )
        })?,
        _ => global.http_timeout_seconds.unwrap_or(60),
    };
    if !(1..=600).contains(&configured) {
        return Err(CosmicError::new(
            "CONFIG_INVALID_TIMEOUT",
            format!("httpTimeoutSeconds 必须在 1..600 之间，当前为 {configured}"),
        ));
    }
    Ok(configured as u64)
}

/// 解析工作区路径。
///
/// 顺序：显式参数 → `COSMIC_WORKSPACE` → 当前环境注册表 → 向上查找 `Merchants/cmssc`。
/// `required` 为真时，显式路径不存在会报 `WORKSPACE_NOT_FOUND`。
pub fn resolve_workspace(
    cli_workspace: Option<&Path>,
    env_workspace: Option<&Path>,
    bundle: &ConfigBundle,
    env_id: &str,
    required: bool,
) -> Result<Option<PathBuf>, CosmicError> {
    let explicit = cli_workspace.or(env_workspace);
    if let Some(path) = explicit {
        return match canonical_dir(path) {
            Some(canonical) => Ok(Some(canonical)),
            None if required => Err(CosmicError::new(
                "WORKSPACE_NOT_FOUND",
                format!("工作区路径不存在：{}", path.display()),
            )
            .with_details(json!({ "workspace": path.display().to_string() }))),
            None => Ok(None),
        };
    }
    if let Some(binding) = bundle.registry.iter().find(|item| item.id == env_id)
        && let Some(path) = binding
            .path
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        && let Some(canonical) = canonical_dir(Path::new(path))
    {
        return Ok(Some(canonical));
    }
    Ok(find_cmssc_from_cwd())
}

fn find_cmssc_from_cwd() -> Option<PathBuf> {
    let mut cursor = fs::canonicalize(env::current_dir().ok()?).ok()?;
    loop {
        if cursor.ends_with(Path::new("Merchants").join("cmssc")) {
            return Some(cursor);
        }
        let candidate = cursor.join("Merchants").join("cmssc");
        if candidate.is_dir() {
            return canonical_dir(&candidate);
        }
        if !cursor.pop() {
            return None;
        }
    }
}

/// 写回环境配置与（可选）工作区注册表，并在需要时更新默认环境。
///
/// 全部写入共用同一把配置锁；失败中止，不包含任何自动修复。
pub fn save_environment(
    files: &ConfigFiles,
    environment: &EnvironmentConfig,
    registry_path: Option<&str>,
    set_default: bool,
) -> Result<(), CosmicError> {
    let writer = ConfigWriter::acquire(&files.dir)?;
    let mut environments = fsutil::read_json_array(&files.environments)?;
    fsutil::upsert_array_entry(
        &mut environments,
        &environment.id,
        environment.to_json_value(),
    )?;
    writer.write_json(&files.environments, &Value::Array(environments))?;

    if let Some(path) = registry_path {
        let mut registry = fsutil::read_json_array(&files.registry)?;
        let binding = WorkspaceBinding {
            id: environment.id.clone(),
            path: Some(path.to_string()),
        };
        fsutil::upsert_array_entry(&mut registry, &environment.id, binding.to_json_value())?;
        writer.write_json(&files.registry, &Value::Array(registry))?;
    }

    if set_default {
        let mut config = fsutil::read_json_object(&files.config)?;
        config.insert(
            "defaultEnv".to_string(),
            Value::String(environment.id.clone()),
        );
        writer.write_json(&files.config, &Value::Object(config))?;
    }
    Ok(())
}

/// `env init` 的 `config.json` 模板（字段与设计文档 §2.2 一致）。
fn config_template() -> Value {
    json!({
        "user": "",
        "appId": "",
        "appSecret": "",
        "tokenExpireSeconds": 7200,
        "defaultEnv": "",
        "threads": 0,
        "httpTimeoutSeconds": 60,
        "maxNestedJarDepth": 3,
    })
}

/// 初始化三份配置文件；仅创建缺失的文件，已存在的文件保持原样。
pub fn init_config_files(files: &ConfigFiles) -> Result<Vec<PathBuf>, CosmicError> {
    fs::create_dir_all(&files.dir).map_err(|err| {
        CosmicError::new(
            "CONFIG_WRITE_FAILED",
            format!("无法创建配置目录 {}：{err}", files.dir.display()),
        )
        .with_details(json!({ "path": files.dir.display().to_string() }))
    })?;
    let mut created = Vec::new();
    write_if_missing(&files.config, &config_template(), &mut created)?;
    write_if_missing(&files.environments, &json!([]), &mut created)?;
    write_if_missing(&files.registry, &json!([]), &mut created)?;
    Ok(created)
}

fn write_if_missing(
    path: &Path,
    value: &Value,
    created: &mut Vec<PathBuf>,
) -> Result<(), CosmicError> {
    if path.is_file() {
        return Ok(());
    }
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|err| CosmicError::internal(format!("序列化配置文件失败：{err}")))?;
    bytes.push(b'\n');
    fs::write(path, &bytes).map_err(|err| {
        CosmicError::new(
            "CONFIG_WRITE_FAILED",
            format!("无法写入配置文件 {}：{err}", path.display()),
        )
        .with_details(json!({ "path": path.display().to_string() }))
    })?;
    created.push(path.to_path_buf());
    Ok(())
}

/// 新增或更新工作区关联（`workspaces-registry.json`）。
pub fn save_workspace(
    files: &ConfigFiles,
    id: &str,
    path: &str,
) -> Result<WorkspaceBinding, CosmicError> {
    let writer = ConfigWriter::acquire(&files.dir)?;
    let mut registry = fsutil::read_json_array(&files.registry)?;
    let binding = WorkspaceBinding {
        id: id.to_string(),
        path: Some(path.to_string()),
    };
    fsutil::upsert_array_entry(&mut registry, id, binding.to_json_value())?;
    writer.write_json(&files.registry, &Value::Array(registry))?;
    Ok(binding)
}

/// 按路径查找工作区关联；优先精确匹配，其次比较规范化路径。
pub fn find_workspace_by_path<'a>(
    registry: &'a [WorkspaceBinding],
    path: &Path,
) -> Option<&'a WorkspaceBinding> {
    let text = path.to_string_lossy();
    let canonical = fs::canonicalize(path).ok();
    registry
        .iter()
        .find(|binding| binding.path.as_deref() == Some(text.as_ref()))
        .or_else(|| {
            let canonical = canonical.as_deref()?;
            registry.iter().find(|binding| {
                binding
                    .path
                    .as_deref()
                    .map(Path::new)
                    .and_then(|candidate| fs::canonicalize(candidate).ok())
                    .as_deref()
                    == Some(canonical)
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::upsert_array_entry;

    fn sample_global() -> GlobalConfig {
        GlobalConfig {
            user: Some("13800000000".into()),
            app_id: Some("Develop_Tool".into()),
            app_secret: Some("secret".into()),
            ..Default::default()
        }
    }

    fn sample_env() -> EnvironmentConfig {
        EnvironmentConfig {
            id: "cmhk_uat".into(),
            name: Some("招商局UAT".into()),
            domain: Some("https://example.com/ierp/".into()),
            tenantid: Some("cmhk-ierp".into()),
            account_id: Some("acct".into()),
            ..Default::default()
        }
    }

    #[test]
    fn environment_validation_accepts_design_sample() {
        let mut warnings = Vec::new();
        validate_environment(&sample_env(), 0, &mut warnings).expect("valid env");
        assert!(warnings.is_empty());
    }

    #[test]
    fn tenantid_is_required() {
        let mut env = sample_env();
        env.tenantid = Some(String::new());
        let mut warnings = Vec::new();
        let err = validate_environment(&env, 0, &mut warnings).expect_err("must fail");
        assert_eq!(err.code, "TENANTID_REQUIRED");
        assert_eq!(err.exit_code, 3);
    }

    #[test]
    fn domain_requires_ierp_context() {
        let mut env = sample_env();
        env.domain = Some("https://example.com/".into());
        let mut warnings = Vec::new();
        let err = validate_environment(&env, 0, &mut warnings).expect_err("must fail");
        assert_eq!(err.code, "CONFIG_INVALID_DOMAIN");
    }

    #[test]
    fn insecure_http_emits_warning() {
        let mut env = sample_env();
        env.domain = Some("http://example.com/ierp".into());
        let mut warnings = Vec::new();
        validate_environment(&env, 0, &mut warnings).expect("valid");
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].code, "INSECURE_HTTP");
    }

    #[test]
    fn effective_environment_inherits_credentials() {
        let bundle = ConfigBundle {
            global: sample_global(),
            environments: vec![sample_env()],
            registry: Vec::new(),
            files: ConfigFiles {
                config: PathBuf::from("C:/tool/config/config.json"),
                environments: PathBuf::from("C:/tool/config/environments.json"),
                registry: PathBuf::from("C:/tool/config/workspaces-registry.json"),
                dir: PathBuf::from("C:/tool/config"),
            },
            warnings: Vec::new(),
        };
        let effective =
            effective_environment(&bundle, "cmhk_uat", Path::new("C:/tool")).expect("effective");
        assert_eq!(effective.user, "13800000000");
        assert_eq!(effective.domain, "https://example.com/ierp");
        assert_eq!(effective.token_expire_seconds, 7200);
        assert_eq!(effective.http_timeout_seconds, 60);
    }

    #[test]
    fn duplicate_env_ids_are_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let config = dir.path().join("config.json");
        let environments = dir.path().join("environments.json");
        fs::write(
            &config,
            r#"{"user":"u","appId":"Develop_Tool","appSecret":"s"}"#,
        )
        .expect("config");
        fs::write(
            &environments,
            r#"[
              {"id":"a","name":"A","domain":"https://example.com/ierp","tenantid":"ierp","accountId":"x"},
              {"id":"a","name":"B","domain":"https://example.com/ierp","tenantid":"ierp","accountId":"x"}
            ]"#,
        )
        .expect("environments");
        let files = ConfigFiles {
            config,
            environments,
            registry: dir.path().join("workspaces-registry.json"),
            dir: dir.path().to_path_buf(),
        };
        let err = match load_config_bundle(files) {
            Ok(_) => panic!("重复环境 id 未被拒绝"),
            Err(err) => err,
        };
        assert_eq!(err.code, "CONFIG_DUPLICATE_ID");
        assert_eq!(err.exit_code, 2);
    }

    #[test]
    fn environment_selection_priority() {
        let workspace = tempfile::tempdir().expect("workspace");
        let mut global = sample_global();
        global.default_env = Some("cmhk_uat".into());
        let mut other = sample_env();
        other.id = "other".into();
        let bundle = ConfigBundle {
            global,
            environments: vec![sample_env(), other],
            registry: vec![WorkspaceBinding {
                id: "other".into(),
                path: Some(workspace.path().display().to_string()),
            }],
            files: ConfigFiles {
                config: PathBuf::from("C:/tool/config/config.json"),
                environments: PathBuf::from("C:/tool/config/environments.json"),
                registry: PathBuf::from("C:/tool/config/workspaces-registry.json"),
                dir: PathBuf::from("C:/tool/config"),
            },
            warnings: Vec::new(),
        };
        assert_eq!(
            select_environment(&bundle, Some("other"), None, None).expect("explicit"),
            "other"
        );
        assert_eq!(
            select_environment(&bundle, None, Some("cmhk_uat"), None).expect("env var"),
            "cmhk_uat"
        );
        assert_eq!(
            select_environment(&bundle, None, None, Some(workspace.path())).expect("workspace"),
            "other"
        );
        assert_eq!(
            select_environment(&bundle, None, None, None).expect("default"),
            "cmhk_uat"
        );
        let err = select_environment(&bundle, Some("missing"), None, None).expect_err("unknown");
        assert_eq!(err.code, "ENV_NOT_FOUND");
    }

    #[test]
    fn upsert_replaces_known_fields_and_keeps_unknown() {
        let mut array = vec![json!({"id":"a","x":1,"keep":"yes"})];
        upsert_array_entry(&mut array, "a", json!({"id":"a","x":2})).expect("upsert");
        assert_eq!(array[0]["x"], 2);
        assert_eq!(array[0]["keep"], "yes");
    }
}
