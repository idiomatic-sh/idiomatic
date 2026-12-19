//! Typed Python relation fixtures shared with the conformance suite.
use crate::fixtures::reading::Expected;
use std::sync::OnceLock;

#[cfg(not(bless))]
use crate::fixtures::contract::Unfilled;

mod annotates;
mod annotation_evaluation;
mod assigns;
mod binding_event;
mod binding_read;
mod binding_resolution;
mod binding_shadow;
mod binding_use;
mod brace_format_field;
mod brace_format_parse;
mod bytes_literal;
mod call_argument;
mod comment;
mod compiler_feature;
mod constant_key;
mod decorates;
mod defines;
mod embedded_expression;
mod expression_shape;
mod expression_type;
mod format_field;
mod format_parse;
mod format_specification;
mod function;
mod function_terminal;
mod identifier;
mod implicit_symbol;
mod indent_region;
mod inherits;
mod interpolated_string_literal;
mod language_target;
mod literal_expression_parse;
mod literal_properties;
mod lookup_scope;
mod numeric_literal;
mod parameter;
mod qualified_name;
mod raw_format_field;
mod raw_format_segment;
mod reference;
mod resolves;
mod scope;
mod semantic_child;
mod semantic_syntax;
mod source_location;
mod standard_library_import;
mod static_call;
mod static_import;
mod string_literal;
mod syntax_child;
mod syntax_error;
mod syntax_tree;
mod token_link;

/// Gather all the independently pinned relation tables.
#[must_use = "caller assembles the fixture bundle from these entries"]
pub(super) fn expected() -> Vec<Expected> {
    vec![
        annotates::expected(),
        annotation_evaluation::expected(),
        assigns::expected(),
        binding_event::expected(),
        binding_read::expected(),
        binding_resolution::expected(),
        binding_shadow::expected(),
        binding_use::expected(),
        brace_format_field::expected(),
        brace_format_parse::expected(),
        bytes_literal::expected(),
        call_argument::expected(),
        comment::expected(),
        compiler_feature::expected(),
        constant_key::expected(),
        decorates::expected(),
        defines::expected(),
        embedded_expression::expected(),
        expression_shape::expected(),
        expression_type::expected(),
        format_field::expected(),
        format_parse::expected(),
        format_specification::expected(),
        function::expected(),
        function_terminal::expected(),
        identifier::expected(),
        implicit_symbol::expected(),
        indent_region::expected(),
        inherits::expected(),
        interpolated_string_literal::expected(),
        language_target::expected(),
        literal_expression_parse::expected(),
        literal_properties::expected(),
        lookup_scope::expected(),
        numeric_literal::expected(),
        parameter::expected(),
        qualified_name::expected(),
        raw_format_field::expected(),
        raw_format_segment::expected(),
        reference::expected(),
        resolves::expected(),
        scope::expected(),
        semantic_child::expected(),
        semantic_syntax::expected(),
        source_location::expected(),
        standard_library_import::expected(),
        static_call::expected(),
        static_import::expected(),
        string_literal::expected(),
        syntax_child::expected(),
        syntax_error::expected(),
        syntax_tree::expected(),
        token_link::expected(),
    ]
}

/// Select the pinned table for one relation without rebuilding the catalog for each case.
pub(crate) fn named(folder: &str) -> Expected {
    static TABLES: OnceLock<Vec<Expected>> = OnceLock::new();
    TABLES
        .get_or_init(expected)
        .iter()
        .find(|table| table.relation == folder)
        .expect("typed reference rows for the selected fixture folder")
        .clone()
}

/// Columns left unfilled by the Python fixtures.
#[cfg(not(bless))]
#[must_use = "caller assembles the fixture bundle from these entries"]
pub(super) fn unfilled() -> Vec<Unfilled> {
    Vec::new()
}
