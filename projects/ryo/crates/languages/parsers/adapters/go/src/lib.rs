//! Standalone, zero-Ryo-kernel-dep pure-Rust strictly iterative O(1)-stack flat preorder Go 1.24 parser.
//!
//! Produces 16-byte [`ryo_parser::tree::types::FlatNode`]`<`[`NodeKind`]`, `[`Field`]`>` arrays validated by
//! [`ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort`], paired with pre-lexed Go lexical tokens, 1-to-1 preorder
//! parent indices, 1-byte operator tags, and a SWAR-accelerated lazy Go comment scanner.

pub use crate::comments::{Scanner, collect_comments_into, scan_comments};
pub use crate::constants::{
    DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP, GO_BOM, MAX_RETAINED_CAPACITY, NODES_RETAIN_CAP,
    TOKENS_RETAIN_CAP,
};
pub use crate::lexer::lex_go;
pub use crate::parser::Storage;
pub use crate::schema::{LexFlags, TokenBitIndex, TokenMaskBits};
pub use crate::syntax::{CommentSpan, Field, LexFlag, NodeKind, WhitespacePresence};
pub use crate::tokens::{LexKind, LexToken, Mask, Operator, ParseSummary, Token};

mod comments;
mod constants;
#[cfg(test)]
mod contract_test;
mod flat_buffer;
mod lexer;
mod lexer_lit;
mod lexer_state;
mod parser;
mod parser_decl;
mod parser_expr;
mod parser_for;
mod parser_frames;
mod parser_func;
mod parser_lit;
mod parser_lookahead;
mod parser_params;
mod parser_postfix;
mod parser_simple_stmt;
mod parser_state;
mod parser_stmt;
mod parser_stmt_frames;
mod parser_switch;
mod parser_types;
mod schema;
mod syntax;
mod tokens;
mod unicode_tables;
