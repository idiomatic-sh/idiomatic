//! A minimal adapter of Ruff 0.16.5's `ruff_python_literal::cformat` parser.
//!
//! The upstream grammar is adapted from `crates/ruff_python_literal/src/cformat.rs` in the
//! Ruff 0.16.5 source tree (MIT license, Astral Software Inc. and contributors). This adapter
//! keeps only decoded string parsing and the fields needed to describe argument consumption;
//! parser-library types and lint policy do not cross this boundary.

use super::service::ParsePercent as _;
use super::types::Failure;
use super::types::PercentGrammar;
use crate::domain::format_syntax::types::{FormatDialect, FormatInput, FormatParseResult};
use crate::outbound::format_syntax::interface::FormatSyntaxPort;

/// The parser used by the Python language composition.
#[derive(Debug)]
pub(crate) struct FormatSyntaxRuffLiteralCformatAdapter<I, F> {
    /// Conversion flag recognition.
    pub(crate) flags: F,
    /// Worker selected at provider construction.
    pub(crate) instruments: I,
}

impl<
    I: ryo_language::Instruments,
    F: crate::domain::format_syntax::interface::ReadFlags + Send + Sync + 'static,
> FormatSyntaxPort for FormatSyntaxRuffLiteralCformatAdapter<I, F>
{
    fn parse(&self, input: FormatInput<'_>, dialect: FormatDialect) -> FormatParseResult {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FormatSyntaxRuffLiteralCformatAdapter.parse)
            )),
            || match dialect {
                FormatDialect::PercentString => match (PercentGrammar {
                    flags: &self.flags,
                    instruments: &self.instruments,
                })
                .parse_percent_string(input)
                {
                    Ok(parsed) => FormatParseResult::Parsed(parsed),
                    Err(Failure::Malformed(error)) => FormatParseResult::Malformed(error),
                    Err(Failure::Unavailable) => FormatParseResult::Unavailable,
                },
            },
        )
    }
}
