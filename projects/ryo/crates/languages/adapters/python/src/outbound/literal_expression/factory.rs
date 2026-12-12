//! Builds the literal-expression syntax adapter. Every dependency arrives from the edge that composes.

use super::interface::LiteralExpressionPort;

/// The `ruff_string_annotation` string-annotation parser adapter.
#[must_use = "returns the string-annotation literal expression parser adapter"]
pub(crate) fn ruff_string_annotation<I>(instruments: I) -> impl LiteralExpressionPort
where
    I: ryo_language::Instruments,
{
    super::adapters::ruff_string_annotation::adapter::LiteralExpressionRuffStringAnnotationAdapter {
        instruments,
    }
}
