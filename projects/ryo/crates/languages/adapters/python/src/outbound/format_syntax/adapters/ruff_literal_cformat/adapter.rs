//! A minimal adapter of Ruff 0.16.5's `ruff_python_literal::cformat` parser.
//!
//! The upstream grammar is adapted from `crates/ruff_python_literal/src/cformat.rs` in the
//! Ruff 0.16.5 source tree (MIT license, Astral Software Inc. and contributors). This adapter
//! keeps only decoded string parsing and the fields needed to describe argument consumption;
//! parser-library types and lint policy do not cross this boundary.

use super::service::ParsePercent;
use super::types::Failure;
use crate::domain::format_syntax::types::{FormatDialect, FormatInput, FormatParseResult};
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;

/// The parser used by the Python language composition.
#[derive(Debug)]
pub(crate) struct FormatSyntaxRuffLiteralCformatAdapter<I, G> {
    /// Grammar chosen for decoded format strings.
    grammar: G,
    /// Recorder selected at provider construction.
    instruments: I,
}

impl<I: ryo_language::Instruments, G: ParsePercent> FormatSyntaxRuffLiteralCformatAdapter<I, G> {
    /// Use the same grammar and recorder for all parse requests.
    pub(super) const fn new(grammar: G, instruments: I) -> Self {
        Self {
            grammar,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, G: ParsePercent + Send + Sync + 'static> FormatSyntaxOutboundPort
    for FormatSyntaxRuffLiteralCformatAdapter<I, G>
{
    fn parse(&self, input: FormatInput<'_>, dialect: FormatDialect) -> FormatParseResult {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FormatSyntaxRuffLiteralCformatAdapter.parse)
            )),
            || match dialect {
                FormatDialect::PercentString => match self.grammar.parse_percent_string(input) {
                    Ok(parsed) => FormatParseResult::Parsed(parsed),
                    Err(Failure::Malformed(error)) => FormatParseResult::Malformed(error),
                    Err(Failure::Unavailable) => FormatParseResult::Unavailable,
                },
            },
        )
    }
}
