//! Builds the brace-format syntax adapter. Every dependency arrives from the edge that composes.

use super::interface::BraceFormatSyntaxPort;

/// The `ruff_literal_braceformat` brace-format parser adapter.
#[must_use = "returns the brace-format syntax parser adapter"]
pub(crate) fn ruff_literal_braceformat() -> impl BraceFormatSyntaxPort {
    super::adapters::ruff_literal_braceformat::grammar::service::RuffLiteralBraceFormat
}
