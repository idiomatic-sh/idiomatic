//! Bind the worker's lexical facts operations.
use super::interface::{LexicalFactsServicePort, LexicalVocabulary};
use super::service::LexicalFactsService;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::{ModelNamesServicePort, NameBatchServicePort};
use crate::domain::model_resolution::interface::ModelResolutionServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::qualification::interface::QualificationServicePort;
use crate::domain::unresolved_names::interface::UnresolvedNamesServicePort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use std::sync::Arc;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    view: Arc<impl ModelViewServicePort + Send + Sync + 'static>,
    lexical: impl ModelLexicalServicePort + Send + Sync + 'static,
    names: impl ModelNamesServicePort + Send + Sync + 'static,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    resolution: impl ModelResolutionServicePort + Send + Sync + 'static,
    vocabulary: LexicalVocabulary<
        impl NameBatchServicePort + 'static,
        impl UnresolvedNamesServicePort + Send + Sync + 'static,
        impl QualificationServicePort + Send + Sync + 'static,
        impl Cells + Send + Sync + 'static,
    >,
    instruments: impl Instruments,
) -> impl LexicalFactsServicePort + Send + Sync + 'static {
    LexicalFactsService::new(
        view,
        lexical,
        names,
        nodes,
        resolution,
        vocabulary,
        instruments,
    )
}
