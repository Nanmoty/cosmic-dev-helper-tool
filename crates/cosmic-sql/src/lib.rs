//! SQL 工具：只读守卫、SQL API 客户端与结果模型。

// CosmicError 携带 details/hint 等上下文字段；错误在 CLI 边界统一透传，不为此拆分错误类型。
#![allow(clippy::result_large_err)]
#![deny(unsafe_op_in_unsafe_fn)]
#![deny(unused_must_use)]

pub mod client;
pub mod guard;

pub use client::{CosmicSqlClient, SqlApiInfo, SqlPresetResult, SqlQueryResult};
pub use guard::{GuardReport, guard_read_only};
