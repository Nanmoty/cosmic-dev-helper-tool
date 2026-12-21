//! 苍穹 Lib 工具：JAR 扫描、SQLite 索引、源码获取与 CFR 反编译。

// CosmicError 携带 details/hint 等上下文字段；错误在 CLI 边界统一透传，不为此拆分错误类型。
#![allow(clippy::result_large_err)]
#![deny(unsafe_op_in_unsafe_fn)]
#![deny(unused_must_use)]

pub mod db;
pub mod find;
pub mod indexer;
pub mod scan;
pub mod source;

use std::path::PathBuf;

use serde::Serialize;

use cosmic_common::error::CosmicError;
use cosmic_common::progress::Reporter;

/// Lib 命令运行上下文。
pub struct LibContext<'a> {
    /// 环境 id。
    pub env_id: String,
    /// 环境名称。
    pub env_name: String,
    /// 已解析、已校验的 lib 目录。
    pub lib_dir: PathBuf,
    /// `<tool_dir>/db/{env_id}_lib.db`。
    pub db_path: PathBuf,
    /// 绑定的工作区（用于项目源码搜索）。
    pub workspace: Option<PathBuf>,
    /// 扫描线程数。
    pub threads: usize,
    /// java 可执行文件。
    pub java_path: String,
    /// 外部 CFR jar 路径；`None` 表示使用内置 CFR。
    pub cfr_jar: Option<PathBuf>,
    /// 最大嵌套 jar 深度。
    pub max_nested_jar_depth: usize,
    /// stderr 报告器。
    pub reporter: &'a Reporter,
}

impl LibContext<'_> {
    /// 校验 `lib_dir` 存在且为目录。
    pub fn validate_lib_dir(&self) -> Result<(), CosmicError> {
        if !self.lib_dir.is_dir() {
            return Err(CosmicError::new(
                "LIB_DIR_MISSING",
                format!(
                    "环境 {} 的 libDir 不存在：{}",
                    self.env_id,
                    self.lib_dir.display()
                ),
            )
            .with_details(serde_json::json!({
                "env": self.env_id,
                "libDir": self.lib_dir.display().to_string(),
            }))
            .with_hint("在 config/environments.json 中为该环境配置有效的 libDir。"));
        }
        Ok(())
    }
}

/// `lib init` 输出。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibInitResult {
    /// 数据库路径。
    pub db_path: String,
    /// 环境 id。
    pub env: String,
    /// lib 根目录。
    pub root_path: String,
    /// 成功索引的 jar 数（含嵌套）。
    pub jar_count: usize,
    /// 去重后的 class 数。
    pub class_count: usize,
    /// 嵌套 jar 数。
    pub nested_jar_count: usize,
    /// 跳过的 jar 数。
    pub skipped_jar_count: usize,
    /// 耗时（毫秒）。
    pub duration_ms: u64,
}

/// `lib sync` 的单个差异 jar。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibSyncJarChange {
    /// 分类目录（相对 `lib_dir`）。
    pub catalog: String,
    /// jar 文件名。
    pub jar_name: String,
    /// 当前文件 SHA-256；删除项为 `null`。
    pub sha256: Option<String>,
    /// 索引中的旧 SHA-256；新增项为 `null`。
    pub old_sha256: Option<String>,
    /// 文件更新时间（UTC ISO-8601）；未知时为 `null`。
    pub update_time: Option<String>,
}

/// `lib sync` 输出。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibSyncResult {
    /// 新增 jar 数。
    pub added: usize,
    /// 变更 jar 数。
    pub updated: usize,
    /// 删除 jar 数。
    pub removed: usize,
    /// 未变化 jar 数。
    pub unchanged: usize,
    /// 新增 jar 相对路径。
    pub added_jars: Vec<String>,
    /// 变更 jar 相对路径。
    pub updated_jars: Vec<String>,
    /// 删除 jar 相对路径。
    pub removed_jars: Vec<String>,
    /// 差异 jar 明细。
    pub jar_list: Vec<LibSyncJarChange>,
    /// 当前 class 数。
    pub class_count: i64,
    /// 失效的缓存行数。
    pub cache_invalidated: usize,
    /// 是否仅预览。
    pub preview: bool,
    /// 跳过的 jar 数。
    pub skipped_jar_count: usize,
    /// 耗时（毫秒）。
    pub duration_ms: u64,
}

/// `lib find` 的单个匹配。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibFindMatch {
    /// FQCN。
    pub class_name: String,
    /// 简单名。
    pub simple_name: String,
    /// 包名。
    pub package_name: String,
    /// jar id。
    pub jar_id: String,
    /// jar 文件名。
    pub jar_name: String,
    /// jar 绝对路径（嵌套为虚拟路径）。
    pub jar_path: String,
    /// 相对 `lib_dir` 的路径。
    pub relative_path: String,
    /// jar SHA-256。
    pub jar_sha256: String,
    /// 嵌套深度。
    pub nested_depth: usize,
    /// class entry。
    pub class_entry: String,
    /// 源码状态。
    pub source_status: String,
    /// 项目源码路径。
    pub project_source_path: Option<String>,
}

/// `lib find` 输出。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibFindResult {
    /// 匹配列表。
    pub matches: Vec<LibFindMatch>,
    /// 简单名多匹配。
    pub ambiguous: bool,
}

/// `lib source` 的源码来源信息。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibSourceInfo {
    /// `project`/`cache`/`sources_jar`/`decompile`。
    pub source_type: String,
    /// 命中的 jar id；项目源码为 `null`。
    pub jar_id: Option<String>,
    /// 命中的 jar 文件名。
    pub jar_name: Option<String>,
    /// jar SHA-256。
    pub jar_sha256: Option<String>,
    /// class entry。
    pub class_entry: Option<String>,
    /// 项目源码绝对路径。
    pub source_path: Option<String>,
    /// 是否写入/命中缓存。
    pub cached: bool,
    /// 源码总行数。
    pub total_lines: usize,
    /// 本次返回行数。
    pub returned_lines: usize,
    /// 是否截断（当前实现不截断）。
    pub truncated: bool,
}

/// `lib source` 输出。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibSourceResult {
    /// FQCN。
    pub class_name: String,
    /// 包名。
    pub package_name: String,
    /// 源码来源信息。
    pub source_info: LibSourceInfo,
    /// 源码全文。
    pub source: String,
}

/// 初始化索引。
pub fn init(context: &LibContext<'_>, force: bool) -> Result<LibInitResult, CosmicError> {
    indexer::init(context, force)
}

/// 同步索引；`preview` 为 `true` 时只输出差异不落库。
pub fn sync(context: &LibContext<'_>, preview: bool) -> Result<LibSyncResult, CosmicError> {
    indexer::sync(context, preview)
}

/// 查找类；`package`/`jar_name` 为可选的精确过滤条件。
pub fn find(
    context: &LibContext<'_>,
    class_name: &str,
    package: Option<&str>,
    jar_name: Option<&str>,
) -> Result<LibFindResult, CosmicError> {
    find::find(context, class_name, package, jar_name)
}

/// 获取类源码。
pub fn source(
    context: &LibContext<'_>,
    class_name: &str,
    jar_id: Option<&str>,
    jar_name: Option<&str>,
    force: bool,
) -> Result<LibSourceResult, CosmicError> {
    source::source(context, class_name, jar_id, jar_name, force)
}
