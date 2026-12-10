//! Builds the literal-expression syntax adapter. Every dependency arrives from the edge that composes.

use super::interface::LiteralExpressionSyntaxPort;

/// The `ruff_string_annotation` string-annotation parser adapter.
#[must_use = "returns the string-annotation literal expression parser adapter"]
pub(crate) fn ruff_string_annotation() -> impl LiteralExpressionSyntaxPort {
    super::adapters::ruff_string_annotation::grammar::service::RuffStringAnnotation
}
