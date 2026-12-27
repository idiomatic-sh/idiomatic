//! Pure-Rust Go lexer, flat preorder parser, token, qualification, and lexical-binding passes.

pub(super) mod bindings;
pub(super) mod bindings_scope;
pub(super) mod go_scope;
pub(super) mod lexer;
pub(super) mod lexer_lit;
pub(super) mod literals;
pub(super) mod parser;
pub(super) mod parser_decl;
pub(super) mod parser_expr;
pub(super) mod parser_for;
pub(super) mod parser_frames;
pub(super) mod parser_lookahead;
pub(super) mod parser_params;
pub(super) mod parser_postfix;
pub(super) mod parser_stmt;
pub(super) mod parser_stmt_frames;
pub(super) mod parser_switch;
#[cfg(test)]
mod parser_test;
pub(super) mod parser_types;
pub(super) mod qualified;
pub(super) mod scanner;
pub(super) mod tokens;
pub(super) mod walk;
