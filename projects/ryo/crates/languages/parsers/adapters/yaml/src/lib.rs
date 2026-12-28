#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use crate::constants::{
    RETAIN_BLOCK_SCALAR_CAP, RETAIN_COMMENT_CAP, RETAIN_NODE_CAP, RETAIN_NODE_FLAG_BITS_CAP,
    RETAIN_NODE_FLAG_CAP, RETAIN_PARSE_FRAME_CAP, RETAIN_SCAN_STACK_CAP, RETAIN_SCAN_TOKEN_CAP,
};
pub use crate::storage::{has_node_flag, lookup_node_flag};
pub use crate::types::{
    YamlBlockChomp, YamlBlockScalarInfo, YamlBlockStyle, YamlCommentSpan, YamlField, YamlLexToken,
    YamlNodeFlagEntry, YamlNodeFlagState, YamlNodeFlags, YamlNodeKind, YamlParseSummary,
    YamlParsedView, YamlParser, YamlSession, YamlStorage, YamlTokenPresence, YamlTokenState,
};

mod constants;
mod parser;
mod parser_eof;
mod parser_leaves;
mod scalar_classify;
mod scanner;
mod scanner_chars;
mod scanner_dispatch;
mod scanner_scalars;
mod storage;
mod types;

#[cfg(test)]
mod lib_test;
