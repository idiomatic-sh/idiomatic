//! Bind the worker's binding facts operations.
use super::interface::BindingFactsServicePort;
use super::service::BindingFactsService;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lookup_path::interface::LookupPathServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::NameBatchServicePort;
use ryo_language::Instruments;
use std::sync::Arc;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    lexical: impl ModelLexical + Send + Sync + 'static,
    facts: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
    lookup: Arc<impl LookupPathServicePort + Send + Sync + 'static>,
    instruments: impl Instruments,
) -> impl BindingFactsServicePort + Send + Sync + 'static {
    BindingFactsService::new(spelling, lexical, facts, lookup, instruments)
}
