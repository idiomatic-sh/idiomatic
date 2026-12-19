//! Bind the worker's pieces service.

use super::interface::PiecesServicePort;
use super::service::PiecesService;
use crate::domain::grammar::interface::GrammarSpanServicePort;
use ryo_language::Instruments;
/// Keep the selected worker inputs for all files in this pass.
pub(crate) fn new(
    instruments: impl Instruments,
    grammar: impl GrammarSpanServicePort + Clone + Send + Sync,
) -> impl PiecesServicePort + Clone + Send + Sync {
    PiecesService::new(instruments, grammar)
}
