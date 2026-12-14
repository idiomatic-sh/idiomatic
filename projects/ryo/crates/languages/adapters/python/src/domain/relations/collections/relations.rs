//! The catalog relations Python fills.

pub(crate) mod annotates;
pub(crate) mod annotation_evaluation;
pub(crate) mod assigns;
pub(crate) mod binding_event;
pub(crate) mod binding_read;
pub(crate) mod binding_resolution;
pub(crate) mod binding_shadow;
pub(crate) mod binding_use;
pub(crate) mod bytes_literal;
pub(crate) mod call_argument;
pub(crate) mod comment;
pub(crate) mod compiler_feature;
pub(crate) mod constant_key;
pub(crate) mod decorates;
pub(crate) mod defines;
pub(crate) mod embedded_expression;
pub(crate) mod expression_shape;
pub(crate) mod expression_type;
pub(crate) mod function;
pub(crate) mod function_terminal;
pub(crate) mod identifier;
pub(crate) mod implicit_symbol;
pub(crate) mod inherits;
pub(crate) mod interpolated_string_literal;
pub(crate) mod language_target;
pub(crate) mod literal_properties;
pub(crate) mod lookup_scope;
pub(crate) mod numeric_literal;
pub(crate) mod parameter;
pub(crate) mod qualified_name;
pub(crate) mod reference;
pub(crate) mod resolves;
pub(crate) mod scope;
pub(crate) mod source_location;
pub(crate) mod standard_library_import;
pub(crate) mod static_call;
pub(crate) mod static_import;
pub(crate) mod string_literal;
pub(crate) mod syntax_error;
pub(crate) mod token_link;

#[cfg(test)]
pub(crate) mod fixtures;

// Pinned expectations import the same typed columns in unit and conformance tests.
#[cfg(test)]
use crate::fixtures::reading as contract;
