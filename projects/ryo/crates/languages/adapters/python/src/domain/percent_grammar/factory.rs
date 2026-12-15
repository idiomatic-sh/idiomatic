//! Construct the percent grammar for one worker.

use super::interface::PercentGrammarServicePort;

/// Keep the selected recorder for the lifetime of this parser.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl PercentGrammarServicePort + Send + Sync + 'static {
    super::service::PercentGrammarService::new(instruments)
}
