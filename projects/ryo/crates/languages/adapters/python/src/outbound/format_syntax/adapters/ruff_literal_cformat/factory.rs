//! Construct the format syntax adapter for one worker.
use super::adapter::FormatSyntaxRuffLiteralCformatAdapter;
use crate::domain::percent_grammar::interface::PercentGrammarServicePort;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use ryo_language::Instruments;

/// Bind the worker's grammar and instruments.
pub(crate) fn new<I, G>(grammar: G, instruments: I) -> impl FormatSyntaxOutboundPort
where
    I: Instruments,
    G: PercentGrammarServicePort + Send + Sync + 'static,
{
    FormatSyntaxRuffLiteralCformatAdapter::new(grammar, instruments)
}
