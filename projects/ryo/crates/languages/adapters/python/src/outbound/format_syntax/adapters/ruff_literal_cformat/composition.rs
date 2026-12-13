//! Bind the format grammar and its adapter to the provider's worker.

use super::adapter::FormatSyntaxRuffLiteralCformatAdapter;
use super::service::{ParsePercent, PercentGrammarService};

/// Share the worker recorder across the adapter span and its grammar pass.
pub(crate) fn parser<I>(
    flags: impl crate::domain::format_syntax::interface::ReadFlags + Send + Sync + 'static,
    instruments: I,
) -> FormatSyntaxRuffLiteralCformatAdapter<I, impl ParsePercent + Send + Sync + 'static>
where
    I: ryo_language::Instruments,
{
    let grammar = PercentGrammarService::new(flags, instruments.clone());
    FormatSyntaxRuffLiteralCformatAdapter::new(grammar, instruments)
}
