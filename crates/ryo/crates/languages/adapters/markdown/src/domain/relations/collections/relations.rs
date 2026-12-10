//! Every catalog relation Markdown fills from a walked syntax tree, one item each.

pub(crate) mod comment;
pub(crate) mod defines;
pub(crate) mod prose;
pub(crate) mod reference;
pub(crate) mod scope;
pub(crate) mod source_location;
pub(crate) mod string_literal;
pub(crate) mod syntax_error;

#[cfg(test)]
pub(crate) mod fixtures;
