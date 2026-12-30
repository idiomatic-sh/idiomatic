#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use crate::constants::{RETAIN_NODE_CAP, RETAIN_STACK_CAP};
pub use crate::storage::JsonParserStorage;
pub use crate::types::{JsonEscapeState, JsonField, JsonNodeKind};

mod constants;
mod parse;
mod scan;
mod storage;
mod types;

#[cfg(test)]
mod lib_test;
