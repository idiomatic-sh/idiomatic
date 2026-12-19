//! Pinned typed rows for every TypeScript relation fixture.
use super::reading::Expected;
use std::sync::OnceLock;

#[cfg(not(bless))]
use super::contract::Unfilled;

mod annotates;
mod assigns;
mod binding_read;
mod binding_use;
mod call_argument;
mod comment;
mod compiler_feature;
mod decorates;
mod defines;
mod directive;
mod embedded;
mod expression_shape;
mod flow_block;
mod flow_edge;
mod flow_member;
mod flow_step;
mod function;
mod inherits;
mod invocation;
mod numeric_literal;
mod parameter;
mod pattern_child;
mod pattern_parse;
mod pattern_syntax;
mod reference;
mod resolves;
mod scope;
mod semantic_child;
mod semantic_syntax;
mod source_location;
mod static_call;
mod static_import;
mod string_literal;
mod syntax_child;
mod syntax_error;
mod syntax_tree;
mod visibility;

/// Gather the fixtures by folder, including inputs that share a relation schema.
#[must_use = "caller assembles the fixture bundle from these entries"]
pub(super) fn expected() -> Vec<Expected> {
    vec![
        annotates::expected(),
        assigns::expected(),
        binding_read::expected(),
        binding_use::expected(),
        call_argument::expected(),
        comment::expected(),
        compiler_feature::expected(),
        decorates::expected(),
        defines::expected(),
        directive::expected(),
        Expected {
            relation: "embedded",
            ..embedded::expected()
        },
        expression_shape::expected(),
        flow_block::expected(),
        flow_edge::expected(),
        flow_member::expected(),
        flow_step::expected(),
        function::expected(),
        inherits::expected(),
        Expected {
            relation: "invocation",
            ..invocation::expected()
        },
        numeric_literal::expected(),
        parameter::expected(),
        pattern_child::expected(),
        pattern_parse::expected(),
        pattern_syntax::expected(),
        reference::expected(),
        resolves::expected(),
        scope::expected(),
        semantic_child::expected(),
        semantic_syntax::expected(),
        source_location::expected(),
        static_call::expected(),
        static_import::expected(),
        string_literal::expected(),
        syntax_child::expected(),
        syntax_error::expected(),
        syntax_tree::expected(),
        visibility::expected(),
    ]
}

/// Return the complete typed oracle for one fixture directory.
pub(crate) fn named(folder: &str) -> Expected {
    static FIXTURES: OnceLock<Vec<Expected>> = OnceLock::new();
    FIXTURES
        .get_or_init(expected)
        .iter()
        .find(|entry| entry.relation == folder)
        .cloned()
        .expect("typed reference rows for the selected fixture folder")
}

#[cfg(not(bless))]
/// Returns local unfilled column reasons for unit-test fixture wiring.
#[must_use = "caller assembles the fixture bundle from these entries"]
pub(super) fn unfilled() -> Vec<Unfilled> {
    Vec::new()
}
