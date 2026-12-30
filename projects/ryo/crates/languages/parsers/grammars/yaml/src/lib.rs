#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use crate::constants::{
    RETAIN_BLOCK_SCALAR_CAP, RETAIN_COMMENT_CAP, RETAIN_NODE_CAP, RETAIN_NODE_FLAG_BITS_CAP,
    RETAIN_NODE_FLAG_CAP, RETAIN_PARSE_FRAME_CAP, RETAIN_SCAN_STACK_CAP, RETAIN_SCAN_TOKEN_CAP,
};
pub use crate::storage::YamlStorage;
pub use crate::syntax::{
    YamlBlockChomp, YamlBlockScalarInfo, YamlBlockStyle, YamlCommentSpan, YamlField, YamlFlagBits,
    YamlIndentColumn, YamlLexToken, YamlNodeFlagEntry, YamlNodeFlagState, YamlNodeFlags,
    YamlNodeKind, YamlParseSummary, YamlParsedView, YamlTokenPresence, YamlTokenState,
    has_node_flag, lookup_node_flag,
};

mod constants;
mod parser;
mod parser_eof;
mod parser_leaves;
mod parser_scalars;
mod parser_state;
mod scalar_classify;
mod scanner;
mod scanner_chars;
mod scanner_dispatch;
mod scanner_scalars;
mod scanner_ws;
mod storage;
mod syntax;
mod types;

#[cfg(test)]
mod lib_test;
