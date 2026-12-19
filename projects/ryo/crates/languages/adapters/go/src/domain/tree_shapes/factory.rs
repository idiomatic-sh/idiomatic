//! Bind the worker's tree shapes service.

use super::interface::TreeShapesServicePort;
use super::service::TreeShapesService;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::expressions::interface::ExpressionsServicePort;
use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::pieces::interface::PiecesServicePort;
use crate::domain::statements::interface::StatementsServicePort;
use ryo_language::Instruments;
/// Keep the selected worker inputs for all files in this pass.
pub(crate) fn new(
    instruments: impl Instruments,
    grammar: impl GrammarServicePort + Send + Sync,
    pieces: impl PiecesServicePort + Send + Sync,
    declarations: impl DeclarationsServicePort + Send + Sync,
    expressions: impl ExpressionsServicePort + Send + Sync,
    statements: impl StatementsServicePort + Send + Sync,
) -> impl TreeShapesServicePort + Send + Sync {
    TreeShapesService::new(
        instruments,
        grammar,
        pieces,
        declarations,
        expressions,
        statements,
    )
}
