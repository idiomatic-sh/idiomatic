#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use crate::constants::{
    COMMENTS_RETAIN_CAP, DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP, HASKELL_BOM, LAYOUT_RETAIN_CAP,
    MAX_RETAINED_CAPACITY, NODES_RETAIN_CAP, TOK_HAS_ESCAPE, TOK_LINE_START, TOK_NO_SPACE_BEFORE,
    TOKENS_RETAIN_CAP,
};
pub use crate::fields::{CommentKind, CommentSpan, Field, ParseSummary};
pub use crate::lex_tokens::{LexKind, LexToken};
pub use crate::parser::Storage;
pub use crate::schema::{LexFlags, TokenBitIndex, TokenMaskBits, VisualCol};
pub use crate::syntax::{LexFlag, NodeKind, WhitespacePresence};
pub use crate::tokens::{Mask, Token};

mod arena;
#[cfg(test)]
mod codex_audit_test;
mod constants;
#[cfg(test)]
mod contract_test;
mod decl;
mod decl_data;
mod decl_data_con;
mod decl_frames;
mod decl_head;
mod decl_header;
mod decl_match;
mod decl_special;
mod decl_types;
mod draft_arena;
mod expr;
mod expr_blocks;
mod expr_delims;
mod expr_do;
mod fields;
mod flat_buffer;
mod frames;
mod lex_tokens;
mod lexer;
mod lexer_classify;
mod lexer_lit;
mod lexer_quote;
mod lexer_scan;
mod parser;
mod pat;
mod schema;
mod state;
mod state_atoms;
mod syntax;
mod tokens;
mod ty;
mod ty_atoms;
