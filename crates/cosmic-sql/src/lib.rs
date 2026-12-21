//! SQL 工具：只读守卫、SQL API 客户端与结果模型。

#![allow(clippy::result_large_err)]

pub mod client;
pub mod guard;

pub use client::{CosmicSqlClient, SqlApiInfo, SqlPresetResult, SqlQueryResult};
pub use guard::{GuardReport, guard_read_only};
