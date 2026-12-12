//! A minimal adapter of Ruff 0.16.5's `ruff_python_literal::format` grammar.
//!
//! The field and brace grammar is adapted from `crates/ruff_python_literal/src/format.rs`
//! (MIT license, Astral Software Inc. and contributors). This adapter keeps only field roots,
//! nesting, summary counts and generic parser categories needed by Python brace-format readers.
use super::service::parse;
use crate::domain::format_syntax::types::FormatInput;
use crate::domain::raw_format::types::BraceFormatResult;
use crate::outbound::brace_format::interface::BraceFormatPort;

/// The parser selected for decoded Python brace-format strings.
pub(crate) struct BraceFormatRuffLiteralBraceformatAdapter;

impl BraceFormatPort for BraceFormatRuffLiteralBraceformatAdapter {
    fn parse(&self, input: FormatInput<'_>) -> BraceFormatResult {
        match parse(input) {
            Ok(parsed) => BraceFormatResult::Parsed(parsed),
            Err(error) => BraceFormatResult::Malformed(error),
        }
    }
}
