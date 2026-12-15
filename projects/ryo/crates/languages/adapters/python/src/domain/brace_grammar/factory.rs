//! Construct the brace grammar for one worker.

use super::interface::BraceGrammarServicePort;

/// Keep the selected recorder for the lifetime of this parser.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl BraceGrammarServicePort + Send + Sync + 'static {
    super::service::BraceGrammarService::new(instruments)
}
