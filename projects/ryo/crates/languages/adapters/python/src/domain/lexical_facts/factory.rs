//! Bind the worker's lexical facts operations.

use super::interface::{LexicalFactsServicePort, LexicalVocabulary};
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_resolution::interface::ModelResolutionServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::qualification::interface::BuiltinWriterServicePort;
use crate::domain::unresolved_names::interface::OriginSymbolsServicePort;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    lexical: impl ModelLexical + Send + Sync + 'static,
    names: impl ModelNames + Send + Sync + 'static,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Send + Sync + 'static,
    resolution: impl ModelResolutionServicePort + Send + Sync + 'static,
    vocabulary: LexicalVocabulary<
        impl NameBatchServicePort + Send + Sync + 'static,
        impl OriginSymbolsServicePort + Send + Sync + 'static,
        impl BuiltinWriterServicePort + Send + Sync + 'static,
    >,
    instruments: impl ryo_language::Instruments,
) -> impl LexicalFactsServicePort + Send + Sync + 'static {
    super::service::LexicalFactsService::new(
        lexical,
        names,
        nodes,
        cells,
        resolution,
        vocabulary,
        instruments,
    )
}
