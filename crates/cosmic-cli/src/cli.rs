//! 命令行参数定义。

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// cosmic-dev-helper 命令行。
#[derive(Parser, Clone)]
#[command(
    name = "cosmic-dev-helper",
    version,
    about = "苍穹开发辅助工具：环境、工作区、元数据、SQL 与 Lib 源码",
    disable_help_subcommand = true
)]
/// 命令行全局参数与子命令。
pub struct Cli {
    /// 环境 id；缺省按 workspace → defaultEnv 解析。
    #[arg(long, global = true, value_name = "id")]
    pub env: Option<String>,
    /// 工作区路径。
    #[arg(long, global = true, value_name = "path")]
    pub workspace: Option<PathBuf>,
    /// 输出到文件（JSON 写完整信封；metadata XML 写原始 XML）。
    #[arg(long, global = true, value_name = "path")]
    pub output: Option<PathBuf>,
    /// 与 --output 联用：JSON 模式 stdout 仅输出文件摘要，完整信封写入文件。
    #[arg(long = "output-summary", global = true)]
    pub output_summary: bool,
    /// 覆盖 config.json。
    #[arg(long, global = true, value_name = "path")]
    pub config: Option<PathBuf>,
    /// debug 日志到 stderr。
    #[arg(long, global = true)]
    pub verbose: bool,
    /// 不输出进度。
    #[arg(long, global = true)]
    pub quiet: bool,
    /// 不输出进度（CI）。
    #[arg(long = "no-progress", global = true)]
    pub no_progress: bool,
    /// 子命令。
    #[command(subcommand)]
    pub command: Command,
}

/// 顶级命令。
#[derive(Subcommand, Clone)]
pub enum Command {
    /// 环境管理。
    Env(EnvCmd),
    /// 工作区管理。
    Workspace(WorkspaceCmd),
    /// 元数据。
    Metadata(MetadataCmd),
    /// SQL。
    Sql(SqlCmd),
    /// Lib。
    Lib(LibCmd),
}

/// `env` 子命令。
#[derive(Args, Clone)]
pub struct EnvCmd {
    /// 操作。
    #[command(subcommand)]
    pub action: EnvAction,
}

/// `env` 操作。
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand, Clone)]
pub enum EnvAction {
    /// 初始化配置文件（仅创建缺失的文件）。
    Init,
    /// 新增/更新环境（先验证，成功后写入）。
    Add(EnvAddArgs),
    /// 列出环境。
    List,
    /// 显示环境配置（默认脱敏 appSecret）。
    Show {
        /// 环境 id。
        #[arg(long)]
        id: String,
        /// 在输出中显示明文 appSecret（注意终端共享风险）。
        #[arg(long = "show-secrets")]
        show_secrets: bool,
    },
    /// 验证环境鉴权、元数据与 SQL。
    Test {
        /// 环境 id。
        #[arg(long)]
        id: String,
    },
    /// 删除环境（规划能力）。
    Remove {
        /// 环境 id。
        #[arg(long)]
        id: String,
    },
    /// 设置默认环境（规划能力）。
    Default {
        /// 环境 id。
        #[arg(long)]
        id: String,
    },
}

/// `env add` 参数。
#[derive(Args, Clone)]
pub struct EnvAddArgs {
    /// 环境 id。
    #[arg(long)]
    pub id: String,
    /// 环境名称。
    #[arg(long)]
    pub name: String,
    /// 苍穹地址（包含 /ierp）。
    #[arg(long)]
    pub domain: String,
    /// 账套 id。
    #[arg(long = "account-id")]
    pub account_id: String,
    /// 租户 id。
    #[arg(long)]
    pub tenantid: String,
    /// 应用 id。
    #[arg(long = "app-id")]
    pub app_id: Option<String>,
    /// 应用密钥（不推荐：可能被进程列表与 shell 历史记录；优先使用
    /// `--app-secret-stdin` 或环境变量 `COSMIC_APP_SECRET`）。
    #[arg(long = "app-secret", value_name = "secret")]
    pub app_secret: Option<String>,
    /// 从标准输入读取应用密钥（读取到 EOF 后去除首尾空白）。
    #[arg(long = "app-secret-stdin", conflicts_with = "app_secret")]
    pub app_secret_stdin: bool,
    /// 登录用户。
    #[arg(long)]
    pub user: Option<String>,
    /// SQL API 路径。
    #[arg(long = "sql-api-url")]
    pub sql_api_url: Option<String>,
    /// JAR 目录。
    #[arg(long = "lib-dir")]
    pub lib_dir: Option<String>,
    /// 设为默认环境。
    #[arg(long = "set-default")]
    pub set_default: bool,
}

/// `workspace` 子命令。
#[derive(Args, Clone)]
pub struct WorkspaceCmd {
    /// 操作。
    #[command(subcommand)]
    pub action: WorkspaceAction,
}

/// `workspace` 操作。
#[derive(Subcommand, Clone)]
pub enum WorkspaceAction {
    /// 列出已注册工作区。
    List,
    /// 查询工作区关联环境。
    Show {
        /// 工作区路径。
        #[arg(long, value_name = "path")]
        path: PathBuf,
    },
    /// 新增或更新工作区。
    Add {
        /// 关联环境 id。
        #[arg(long)]
        id: String,
        /// 工作区路径。
        #[arg(long, value_name = "path")]
        path: PathBuf,
    },
    /// 删除工作区关联（规划能力）。
    Remove {
        /// 工作区路径。
        #[arg(long, value_name = "path")]
        path: PathBuf,
    },
    /// 识别项目结构（规划能力）。
    Scan {
        /// 项目根目录。
        #[arg(long, value_name = "path")]
        path: PathBuf,
    },
}

/// `metadata` 子命令。
#[derive(Args, Clone)]
pub struct MetadataCmd {
    /// 操作。
    #[command(subcommand)]
    pub action: MetadataAction,
}

/// `metadata` 操作。
#[derive(Subcommand, Clone)]
pub enum MetadataAction {
    /// 获取设计时表单元数据。
    Form(FormArgs),
    /// 获取设计时实体元数据。
    Entity(EntityArgs),
    /// 读取并解析本地元数据文件。
    Local(LocalFileArgs),
}

/// 元数据输出格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FormatArg {
    /// 统一 JSON 树。
    Json,
    /// 原始 XML（不解析）。
    Xml,
}

/// `metadata form` 参数。
#[derive(Args, Clone)]
pub struct FormArgs {
    /// 表单/页面元数据标识。
    #[arg(long)]
    pub form: String,
    /// 输出格式。
    #[arg(long, value_enum, default_value = "json")]
    pub format: FormatArg,
    /// 仅输出精简摘要（标识、表名、dbRoute、统计等）。
    #[arg(long)]
    pub summary: bool,
}

/// `metadata entity` 参数。
#[derive(Args, Clone)]
pub struct EntityArgs {
    /// 实体元数据标识。
    #[arg(long)]
    pub entity: String,
    /// 输出格式。
    #[arg(long, value_enum, default_value = "json")]
    pub format: FormatArg,
    /// 仅输出精简摘要（标识、表名、dbRoute、统计等）。
    #[arg(long)]
    pub summary: bool,
}

/// `metadata local` 参数。
#[derive(Args, Clone)]
pub struct LocalFileArgs {
    /// 本地元数据文件路径。
    #[arg(long, value_name = "path")]
    pub file: PathBuf,
    /// 输出格式。
    #[arg(long, value_enum, default_value = "json")]
    pub format: FormatArg,
    /// 仅输出精简摘要（标识、表名、dbRoute、统计等）。
    #[arg(long)]
    pub summary: bool,
}

/// `sql` 子命令。
#[derive(Args, Clone)]
pub struct SqlCmd {
    /// 操作。
    #[command(subcommand)]
    pub action: SqlAction,
}

/// `sql` 操作。
#[derive(Subcommand, Clone)]
pub enum SqlAction {
    /// 执行只读查询。
    Query(SqlQueryArgs),
    /// 查询物理表列清单（无需手工拼接 information_schema）。
    Columns(SqlColumnsArgs),
    /// 预置 SQL 查询。
    Preset(SqlPresetArgs),
}

/// `sql query` 参数。
#[derive(Args, Clone)]
pub struct SqlQueryArgs {
    /// 数据库路由。
    #[arg(long = "db-route")]
    pub db_route: String,
    /// SQL 文本。
    #[arg(long)]
    pub sql: Option<String>,
    /// SQL 文件。
    #[arg(long, value_name = "path")]
    pub file: Option<PathBuf>,
    /// 只校验守卫，不发请求。
    #[arg(long = "dry-run")]
    pub dry_run: bool,
    /// 可重试错误（瞬时故障/限流等）的最大重试次数；0 关闭自动重试。
    #[arg(long, default_value_t = 1)]
    pub retry: u32,
    /// 最多返回行数（服务端返回后在本地截断并告警）。
    #[arg(long = "max-rows", value_name = "n")]
    pub max_rows: Option<usize>,
}

/// 表结构查询的数据库方言。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DialectArg {
    /// MySQL / MySQL 兼容。
    #[value(name = "mysql")]
    Mysql,
    /// Oracle。
    #[value(name = "oracle")]
    Oracle,
    /// PostgreSQL。
    #[value(name = "postgres", alias = "postgresql", alias = "pg")]
    Postgres,
    /// SQL Server。
    #[value(name = "sqlserver", alias = "mssql")]
    SqlServer,
    /// 达梦 DM。
    #[value(name = "dm", alias = "dameng")]
    Dm,
}

/// `sql columns` 参数。
#[derive(Args, Clone)]
pub struct SqlColumnsArgs {
    /// 物理表名（仅字母、数字、下划线、$）。
    #[arg(long)]
    pub table: String,
    /// 数据库路由。
    #[arg(long = "db-route")]
    pub db_route: String,
    /// 数据库方言。
    #[arg(long, value_enum, default_value = "mysql")]
    pub dialect: DialectArg,
    /// 数据库 schema/owner（MySQL 缺省使用 DATABASE()）。
    #[arg(long)]
    pub schema: Option<String>,
    /// 可重试错误的最大重试次数；0 关闭自动重试。
    #[arg(long, default_value_t = 1)]
    pub retry: u32,
}

/// `sql preset` 参数。
#[derive(Args, Clone)]
pub struct SqlPresetArgs {
    /// 预置查询类型，例如 getMetaInfoByNumberOrNameLike。
    #[arg(long = "type", value_name = "type")]
    pub query_type: String,
    /// 查询关键字。
    #[arg(long)]
    pub keyword: String,
    /// 可重试错误的最大重试次数；0 关闭自动重试。
    #[arg(long, default_value_t = 1)]
    pub retry: u32,
}

/// `lib` 子命令。
#[derive(Args, Clone)]
pub struct LibCmd {
    /// 操作。
    #[command(subcommand)]
    pub action: LibAction,
}

/// `lib` 操作。
#[derive(Subcommand, Clone)]
pub enum LibAction {
    /// 建立索引。
    Init {
        /// 删除并重建（源码缓存会丢失）。
        #[arg(long)]
        force: bool,
    },
    /// 增量同步。
    Sync {
        /// 只预览差异，不写库。
        #[arg(long)]
        preview: bool,
    },
    /// 查找类。
    Find {
        /// FQCN 或简单类名。
        #[arg(long)]
        class: String,
        /// 按包名精确过滤。
        #[arg(long)]
        package: Option<String>,
        /// 按 JAR 文件名精确过滤。
        #[arg(long = "jar-name")]
        jar_name: Option<String>,
    },
    /// 获取源码。
    Source {
        /// FQCN。
        #[arg(long)]
        class: String,
        /// JAR 索引 id。
        #[arg(long = "jar-id")]
        jar_id: Option<String>,
        /// JAR 文件名。
        #[arg(long = "jar-name")]
        jar_name: Option<String>,
        /// 跳过源码缓存。
        #[arg(long)]
        force: bool,
    },
    /// 查询类的方法（规划能力）。
    Methods(LibClassQueryArgs),
    /// 查询类的字段（规划能力）。
    Fields(LibClassQueryArgs),
    /// 查询继承关系（规划能力）。
    Hierarchy(LibClassQueryArgs),
    /// 查询类引用（规划能力）。
    References(LibClassQueryArgs),
    /// 查询注解（规划能力）。
    Annotations(LibClassQueryArgs),
    /// 查询类或 JAR 依赖（规划能力）。
    Dependencies(LibClassQueryArgs),
}

/// 规划中 `lib` 结构查询的通用参数。
#[derive(Args, Clone)]
pub struct LibClassQueryArgs {
    /// FQCN。
    #[arg(long)]
    pub class: String,
    /// JAR 索引 id。
    #[arg(long = "jar-id")]
    pub jar_id: Option<String>,
    /// JAR 文件名。
    #[arg(long = "jar-name")]
    pub jar_name: Option<String>,
}

/// 命令名（用于 execution.command）。
pub fn command_name(command: &Command) -> &'static str {
    match command {
        Command::Env(cmd) => match cmd.action {
            EnvAction::Init => "env.init",
            EnvAction::Add(_) => "env.add",
            EnvAction::List => "env.list",
            EnvAction::Show { .. } => "env.show",
            EnvAction::Test { .. } => "env.test",
            EnvAction::Remove { .. } => "env.remove",
            EnvAction::Default { .. } => "env.default",
        },
        Command::Workspace(cmd) => match cmd.action {
            WorkspaceAction::List => "workspace.list",
            WorkspaceAction::Show { .. } => "workspace.show",
            WorkspaceAction::Add { .. } => "workspace.add",
            WorkspaceAction::Remove { .. } => "workspace.remove",
            WorkspaceAction::Scan { .. } => "workspace.scan",
        },
        Command::Metadata(cmd) => match cmd.action {
            MetadataAction::Form(_) => "metadata.form",
            MetadataAction::Entity(_) => "metadata.entity",
            MetadataAction::Local(_) => "metadata.local",
        },
        Command::Sql(cmd) => match cmd.action {
            SqlAction::Query(_) => "sql.query",
            SqlAction::Columns(_) => "sql.columns",
            SqlAction::Preset(_) => "sql.preset",
        },
        Command::Lib(cmd) => match cmd.action {
            LibAction::Init { .. } => "lib.init",
            LibAction::Sync { .. } => "lib.sync",
            LibAction::Find { .. } => "lib.find",
            LibAction::Source { .. } => "lib.source",
            LibAction::Methods(_) => "lib.methods",
            LibAction::Fields(_) => "lib.fields",
            LibAction::Hierarchy(_) => "lib.hierarchy",
            LibAction::References(_) => "lib.references",
            LibAction::Annotations(_) => "lib.annotations",
            LibAction::Dependencies(_) => "lib.dependencies",
        },
    }
}
