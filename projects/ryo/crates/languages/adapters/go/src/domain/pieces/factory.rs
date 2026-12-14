//! Bind the worker's pieces service.

use super::interface::PiecesServicePort;
use crate::domain::grammar::interface::GrammarSpanServicePort;
use ryo_language::Instruments;

/// Keep the selected worker inputs for all files in this pass.
pub(crate) fn new(
    instruments: impl Instruments,
    grammar: impl GrammarSpanServicePort + Clone + Send + Sync,
) -> impl PiecesServicePort + Clone + Send + Sync {
    super::service::PiecesService::new(instruments, grammar)
}
