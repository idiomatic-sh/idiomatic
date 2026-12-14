//! Bind the worker's grammar service.

use super::interface::GrammarServicePort;
use ryo_language::Instruments;

/// Keep the selected worker inputs for all files in this pass.
pub(crate) fn new(instruments: impl Instruments) -> impl GrammarServicePort + Clone + Send + Sync {
    super::service::GrammarService::new(instruments)
}
