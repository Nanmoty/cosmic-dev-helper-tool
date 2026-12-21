//! SQL 客户端抽象；元数据实体解析通过该接口查询 `sys.meta`，避免循环依赖。

use serde_json::Value;

use crate::error::CosmicError;

/// 只读 SQL 查询接口。
pub trait SqlApiClient {
    /// 执行只读查询并返回行数组；失败时返回统一错误。
    fn query_rows(&self, db_route: &str, sql: &str) -> Result<Vec<Value>, CosmicError>;
}
