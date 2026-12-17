//! Select the terminal algebra used by one worker.
use super::interface::TerminalFlowServicePort;
use super::service::TerminalFlowService;
use ryo_language::Instruments;
/// Retain the worker's recorder for all statement folds.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl TerminalFlowServicePort + Send + Sync + 'static {
    TerminalFlowService::new(instruments)
}
