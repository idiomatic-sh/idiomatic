//! Bind the worker's expressions service.

use super::interface::ExpressionsServicePort;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::pieces::interface::PiecesServicePort;
use ryo_language::Instruments;

/// Keep the selected worker inputs for all files in this pass.
pub(crate) fn new(
    instruments: impl Instruments,
    grammar: impl GrammarServicePort + Send + Sync,
    pieces: impl PiecesServicePort + Send + Sync,
    declarations: impl DeclarationsServicePort + Send + Sync,
) -> impl ExpressionsServicePort + Send + Sync {
    super::service::ExpressionsService::new(instruments, grammar, pieces, declarations)
}
