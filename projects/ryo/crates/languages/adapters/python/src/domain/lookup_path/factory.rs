//! Bind the worker's lookup path operations.
use super::interface::LookupPathServicePort;
use super::service::LookupPathService;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use ryo_language::Instruments;
use std::sync::Arc;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    lexical: impl ModelLexicalServicePort + Send + Sync + 'static,
    facts: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
    declarations: impl ModelDeclarationsServicePort + Send + Sync + 'static,
    definitions: impl ModelDefinitionsServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl LookupPathServicePort + Send + Sync + 'static {
    LookupPathService::new(
        spelling,
        lexical,
        facts,
        declarations,
        definitions,
        instruments,
    )
}
