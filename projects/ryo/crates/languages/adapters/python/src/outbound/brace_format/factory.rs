//! Builds the brace-format syntax adapter. Every dependency arrives from the edge that composes.

use super::interface::BraceFormatOutboundPort;

/// The `ruff_literal_braceformat` brace-format parser adapter.
#[must_use = "returns the brace-format syntax parser adapter"]
pub(crate) fn ruff_literal_braceformat<I>(instruments: I) -> impl BraceFormatOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapters::ruff_literal_braceformat::composition::parser(instruments)
}
