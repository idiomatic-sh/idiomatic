//! Construct the brace format adapter for one worker.
use super::adapter::BraceFormatRuffLiteralBraceformatAdapter;
use crate::domain::brace_grammar::interface::BraceGrammarServicePort;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use ryo_language::Instruments;

/// Bind the worker's grammar and instruments.
pub(crate) fn new<I, G>(grammar: G, instruments: I) -> impl BraceFormatOutboundPort
where
    I: Instruments,
    G: BraceGrammarServicePort + Send + Sync + 'static,
{
    BraceFormatRuffLiteralBraceformatAdapter::new(grammar, instruments)
}
