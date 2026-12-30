//! Internal parsing, block-lowering, document-finalization, tokenization, fact, and comment passes.

pub(super) mod arena;
pub(super) mod blank_lines;
pub(super) mod blocks;
pub(super) mod comments;
pub(super) mod facts;
pub(super) mod finish;
pub(super) mod parse;
pub(super) mod token_sink;
pub(super) mod tokens;
