//! Construct the format syntax adapter for one worker.

use crate::domain::percent_grammar::interface::PercentGrammarServicePort;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;

/// Bind the worker's grammar and instruments.
pub(crate) fn new<I, G>(grammar: G, instruments: I) -> impl FormatSyntaxOutboundPort
where
    I: ryo_language::Instruments,
    G: PercentGrammarServicePort + Send + Sync + 'static,
{
    super::adapter::FormatSyntaxRuffLiteralCformatAdapter::new(grammar, instruments)
}
