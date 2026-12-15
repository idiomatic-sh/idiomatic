//! Construct the brace format adapter for one worker.

use crate::domain::brace_grammar::interface::BraceGrammarServicePort;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;

/// Bind the worker's grammar and instruments.
pub(crate) fn new<I, G>(grammar: G, instruments: I) -> impl BraceFormatOutboundPort
where
    I: ryo_language::Instruments,
    G: BraceGrammarServicePort + Send + Sync + 'static,
{
    super::adapter::BraceFormatRuffLiteralBraceformatAdapter::new(grammar, instruments)
}
