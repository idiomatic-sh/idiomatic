//! Bind the worker's lexical facts operations.

use super::interface::{LexicalFactsServicePort, Vocabulary};
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_resolution::interface::ModelResolution;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::qualification::interface::BuiltinWriterServicePort;
use crate::domain::unresolved_names::interface::OriginSymbolsServicePort;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    lexical: impl ModelLexical + Clone + Send + Sync + 'static,
    names: impl ModelNames + Clone + Send + Sync + 'static,
    nodes: impl NodeServicePort + Clone + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Clone + Send + Sync + 'static,
    resolution: impl ModelResolution + Clone + Send + Sync + 'static,
    vocabulary: Vocabulary<
        impl NameBatchServicePort + Clone + Send + Sync + 'static,
        impl OriginSymbolsServicePort + Clone + Send + Sync + 'static,
        impl BuiltinWriterServicePort + Clone + Send + Sync + 'static,
    >,
    instruments: impl ryo_language::Instruments,
) -> impl LexicalFactsServicePort + Clone + Send + Sync + 'static {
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
