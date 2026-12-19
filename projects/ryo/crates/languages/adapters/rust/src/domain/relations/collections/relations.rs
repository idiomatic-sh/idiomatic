//! One collection: each relation the language reads from a file's tree, in order.

#[cfg(test)]
pub(crate) mod fixtures;

pub(crate) mod annotates;
pub(crate) mod assigns;
pub(crate) mod attribute_path;
pub(crate) mod call_argument;
pub(crate) mod comment;
pub(crate) mod decorates;
pub(crate) mod defines;
pub(crate) mod expression_shape;
pub(crate) mod function;
pub(crate) mod inherits;
pub(crate) mod numeric_literal;
pub(crate) mod parameter;
pub(crate) mod reference;
pub(crate) mod resolves;
pub(crate) mod scope;
pub(crate) mod source_location;
pub(crate) mod static_call;
pub(crate) mod static_import;
pub(crate) mod string_literal;
pub(crate) mod syntax_error;
pub(crate) mod visibility;
