#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use crate::constants::{
    COMMENTS_RETAIN_CAP, DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP, HASKELL_BOM, LAYOUT_RETAIN_CAP,
    MAX_RETAINED_CAPACITY, NODES_RETAIN_CAP, TOK_HAS_ESCAPE, TOK_LINE_START, TOK_NO_SPACE_BEFORE,
    TOKENS_RETAIN_CAP,
};
pub use crate::fields::{
    HaskellCommentKind, HaskellCommentSpan, HaskellField, HaskellParseSummary,
};
pub use crate::lex_tokens::{HaskellLexKind, HaskellLexToken};
pub use crate::parser::HaskellParserStorage;
pub use crate::schema::{HaskellLexFlags, HaskellTokenBitIndex, HaskellTokenMaskBits, VisualCol};
pub use crate::syntax::{HaskellFlag, HaskellNodeKind, HaskellWhitespacePresence};
pub use crate::tokens::{HaskellTokenKind, HaskellTokenMask};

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
mod expr;
mod expr_blocks;
mod expr_delims;
mod expr_do;
mod fields;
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
