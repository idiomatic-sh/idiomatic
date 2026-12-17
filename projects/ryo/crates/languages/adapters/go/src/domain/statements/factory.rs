//! Bind the worker's statements service.

use super::interface::StatementsServicePort;
use super::service::StatementsService;
use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::pieces::interface::PiecesServicePort;
use ryo_language::Instruments;
/// Keep the selected worker inputs for all files in this pass.
pub(crate) fn new(
    instruments: impl Instruments,
    grammar: impl GrammarServicePort + Send + Sync,
    pieces: impl PiecesServicePort + Send + Sync,
) -> impl StatementsServicePort + Send + Sync {
    StatementsService::new(instruments, grammar, pieces)
}
