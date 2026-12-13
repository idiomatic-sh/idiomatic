//! Builds the percent-format syntax adapter. Every dependency arrives from the edge that composes.

use super::interface::FormatSyntaxPort;

/// The `ruff_literal_cformat` percent-format parser adapter.
#[must_use = "returns the percent-format syntax parser adapter"]
pub(crate) fn ruff_literal_cformat<I>(
    flags: impl crate::domain::format_syntax::interface::ReadFlags + Send + Sync + 'static,
    instruments: I,
) -> impl FormatSyntaxPort
where
    I: ryo_language::Instruments,
{
    super::adapters::ruff_literal_cformat::adapter::FormatSyntaxRuffLiteralCformatAdapter {
        flags,
        instruments,
    }
}
