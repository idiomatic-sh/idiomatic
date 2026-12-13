//! A minimal adapter of Ruff 0.16.5's `ruff_python_literal::format` grammar.
//!
//! The field and brace grammar is adapted from `crates/ruff_python_literal/src/format.rs`
//! (MIT license, Astral Software Inc. and contributors). This adapter keeps only field roots,
//! nesting, summary counts and generic parser categories needed by Python brace-format readers.
use super::service::ParseBraces;
use crate::domain::format_syntax::types::FormatInput;
use crate::domain::raw_format::types::BraceFormatResult;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;

/// The parser selected for decoded Python brace-format strings.
#[derive(Debug)]
pub(crate) struct BraceFormatRuffLiteralBraceformatAdapter<I, G> {
    /// Grammar chosen for decoded format strings.
    grammar: G,
    /// Recorder selected at provider construction.
    instruments: I,
}

impl<I: ryo_language::Instruments, G: ParseBraces> BraceFormatRuffLiteralBraceformatAdapter<I, G> {
    /// Use the same grammar and recorder for all parse requests.
    pub(super) const fn new(grammar: G, instruments: I) -> Self {
        Self {
            grammar,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, G: ParseBraces + Send + Sync + 'static> BraceFormatOutboundPort
    for BraceFormatRuffLiteralBraceformatAdapter<I, G>
{
    fn parse(&self, input: FormatInput<'_>) -> BraceFormatResult {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BraceFormatRuffLiteralBraceformatAdapter.parse)
            )),
            || match self.grammar.parse(input) {
                Ok(parsed) => BraceFormatResult::Parsed(parsed),
                Err(error) => BraceFormatResult::Malformed(error),
            },
        )
    }
}
