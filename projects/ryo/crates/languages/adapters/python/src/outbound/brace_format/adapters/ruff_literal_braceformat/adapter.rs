//! A minimal adapter of Ruff 0.16.5's `ruff_python_literal::format` grammar.
//!
//! The field and brace grammar is adapted from `crates/ruff_python_literal/src/format.rs`
//! (MIT license, Astral Software Inc. and contributors). This adapter keeps only field roots,
//! nesting, summary counts and generic parser categories needed by Python brace-format readers.
use super::service::BraceGrammarServicePort as _;
use crate::domain::format_syntax::types::FormatInput;
use crate::domain::raw_format::types::BraceFormatResult;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;

/// The parser selected for decoded Python brace-format strings.
#[derive(Debug)]
pub(super) struct BraceFormatRuffLiteralBraceformatAdapter<I> {
    /// Kit selected by the provider composition root.
    pub(super) instruments: I,
}

impl<I> BraceFormatRuffLiteralBraceformatAdapter<I> {
    /// Bind the inputs for the lifetime of this worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> BraceFormatOutboundPort
    for BraceFormatRuffLiteralBraceformatAdapter<I>
{
    fn parse(&self, input: FormatInput<'_>) -> BraceFormatResult {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BraceFormatRuffLiteralBraceformatAdapter.parse)
            )),
            || match self.parse_braces(input) {
                Ok(parsed) => BraceFormatResult::Parsed(parsed),
                Err(error) => BraceFormatResult::Malformed(error),
            },
        )
    }
}
