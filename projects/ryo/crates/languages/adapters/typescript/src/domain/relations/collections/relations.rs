//! One collection: each relation the language reads from a file's tree, in order.

#[cfg(test)]
use crate::fixtures::reading as contract;

#[cfg(test)]
pub(crate) mod fixtures;

pub(crate) mod call_argument;

pub(crate) mod resolves;

pub(crate) mod binding_read;

pub(crate) mod binding_use;

pub(crate) mod source_location;

pub(crate) mod syntax_error;

pub(crate) mod comment;

pub(crate) mod compiler_feature;

pub(crate) mod string_literal;

pub(crate) mod numeric_literal;

pub(crate) mod expression_shape;

pub(crate) mod function;

pub(crate) mod scope;

pub(crate) mod static_import;

pub(crate) mod parameter;

pub(crate) mod defines;

pub(crate) mod reference;

pub(crate) mod static_call;

pub(crate) mod annotates;

pub(crate) mod assigns;

pub(crate) mod decorates;

pub(crate) mod inherits;

pub(crate) mod directive;
pub(crate) mod visibility;

pub(crate) mod pattern_child;
pub(crate) mod pattern_parse;
pub(crate) mod pattern_syntax;

pub(crate) mod flow_block;
pub(crate) mod flow_edge;
pub(crate) mod flow_member;
pub(crate) mod flow_step;
