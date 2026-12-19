//! Bind the worker's declarations service.

use super::interface::DeclarationsServicePort;
use super::service::DeclarationsService;
use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::pieces::interface::NodePiecesServicePort;
use ryo_language::Instruments;
/// Keep the selected worker inputs for all files in this pass.
pub(crate) fn new(
    instruments: impl Instruments,
    grammar: impl GrammarServicePort + Clone + Send + Sync,
    pieces: impl NodePiecesServicePort + Clone + Send + Sync,
) -> impl DeclarationsServicePort + Clone + Send + Sync {
    DeclarationsService::new(instruments, grammar, pieces)
}
