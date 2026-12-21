//! cosmic 工具公共基础能力。
//!
//! 包含统一错误与退出码、配置模型与选择、路径解析、HTTP/鉴权、日志、
//! stderr NDJSON 进度以及通用校验工具。

// CosmicError 携带 details/hint 等上下文字段；错误在 CLI 边界统一透传，不为此拆分错误类型。
#![allow(clippy::result_large_err)]
#![deny(unsafe_op_in_unsafe_fn)]
#![deny(unused_must_use)]

pub mod auth;
pub mod config;
pub mod error;
pub mod fsutil;
pub mod http;
pub mod logging;
pub mod paths;
pub mod progress;
pub mod sql_client;
pub mod utils;

pub use error::{CosmicError, Warning};

/// 工具版本。
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");
