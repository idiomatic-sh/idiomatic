//! Bind the format grammar and its adapter to the provider's worker.

use super::adapter::BraceFormatRuffLiteralBraceformatAdapter;
use super::service::{BraceGrammarService, ParseBraces};

/// Share the worker recorder across the adapter span and its grammar pass.
pub(crate) fn parser<I>(
    instruments: I,
) -> BraceFormatRuffLiteralBraceformatAdapter<I, impl ParseBraces + Send + Sync + 'static>
where
    I: ryo_language::Instruments,
{
    let grammar = BraceGrammarService::new(instruments.clone());
    BraceFormatRuffLiteralBraceformatAdapter::new(grammar, instruments)
}
