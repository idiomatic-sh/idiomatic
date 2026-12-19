//! Construct the percent grammar for one worker.
use super::interface::PercentGrammarServicePort;
use super::service::PercentGrammarService;
use ryo_language::Instruments;

/// Keep the selected recorder for the lifetime of this parser.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl PercentGrammarServicePort + Send + Sync + 'static {
    PercentGrammarService::new(instruments)
}
