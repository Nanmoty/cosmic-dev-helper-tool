//! 苍穹元数据工具：在线元数据获取与统一 JSON 结构转换。

// CosmicError 携带 details/hint 等上下文字段；错误在 CLI 边界统一透传，不为此拆分错误类型。
#![allow(clippy::result_large_err)]
#![deny(unsafe_op_in_unsafe_fn)]
#![deny(unused_must_use)]

pub mod online;
pub mod unified;
