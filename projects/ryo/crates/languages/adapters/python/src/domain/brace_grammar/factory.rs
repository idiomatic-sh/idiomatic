//! Construct the brace grammar for one worker.
use super::interface::BraceGrammarServicePort;
use super::service::BraceGrammarService;
use ryo_language::Instruments;

/// Keep the selected recorder for the lifetime of this parser.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl BraceGrammarServicePort + Send + Sync + 'static {
    BraceGrammarService::new(instruments)
}
