#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use crate::constants::{
    COMMENTS_RETAIN_CAP, DRAFT_RETAIN_CAP, ELIXIR_BOM, FRAMES_RETAIN_CAP, MAX_RETAINED_CAPACITY,
    NODES_RETAIN_CAP, TOK_FLAG_FOLLOWED_BY_SPACE, TOK_FLAG_HEREDOC, TOK_FLAG_KEYWORD_SUFFIX,
    TOK_FLAG_PRECEDED_BY_NEWLINE, TOK_FLAG_PRECEDED_BY_SPACE, TOK_FLAG_SINGLE_QUOTE,
    TOKENS_RETAIN_CAP,
};
pub use crate::operators::{
    ElixirOperator, ElixirOperatorSpelling, leaf_token_for_node, lex_to_token,
};
pub use crate::parser::ElixirParserStorage;
pub use crate::schema::{ElixirLexFlags, ElixirTokenBitIndex};
pub use crate::syntax::{
    ElixirCommentSpan, ElixirField, ElixirFlag, ElixirNodeKind, ElixirWhitespacePresence,
};
pub use crate::tokens::{
    ElixirLexKind, ElixirLexToken, ElixirParseSummary, ElixirTokenKind, ElixirTokenLookup,
    ElixirTokenMask,
};

mod blocks;
mod constants;
mod expr;
mod frames;
mod items;
mod lexer;
mod lexer_atoms;
mod lexer_ops;
mod lexer_quoted;
mod lexer_state;
mod operators;
mod parser;
mod parser_state;
mod postfix;
mod schema;
mod syntax;
mod tokens;
mod unicode_ident;
mod unicode_ident_extra;

#[cfg(test)]
mod codex_test;
#[cfg(test)]
mod lib_test;
