//! Pure-Rust iterative Bash parser, token projection, facts, and binding passes.

pub(super) mod bindings;
pub(super) mod bindings_steps;
pub(super) mod expr_key;
pub(super) mod facts;
pub(super) mod flatten;
pub(super) mod parser;
pub(super) mod parser_arith;
pub(super) mod parser_assign;
pub(super) mod parser_case_for;
pub(super) mod parser_cmd;
pub(super) mod parser_compound;
pub(super) mod parser_cond;
pub(super) mod parser_core;
pub(super) mod parser_expand;
pub(super) mod parser_frames;
pub(super) mod parser_redir;
pub(super) mod parser_simple;
pub(super) mod parser_subscript;
pub(super) mod parser_word;
pub(super) mod parser_word_atoms;
pub(super) mod scope_bindings;
pub(super) mod string_decode;
pub(super) mod tokens;

#[cfg(test)]
mod parser_audit_test;
#[cfg(test)]
mod parser_corpus_test;
#[cfg(test)]
mod probe_test;
