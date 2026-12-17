//! Bind the worker's binding facts operations.
use super::interface::BindingFactsServicePort;
use super::service::BindingFactsService;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lookup_path::interface::LookupPathServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use ryo_language::Instruments;
use std::sync::Arc;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    view: Arc<impl ModelViewServicePort + Send + Sync + 'static>,
    spelling: impl NameBatchServicePort,
    lexical: impl ModelLexicalServicePort + Send + Sync + 'static,
    facts: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
    lookup: Arc<impl LookupPathServicePort + Send + Sync + 'static>,
    instruments: impl Instruments,
) -> impl BindingFactsServicePort + Send + Sync + 'static {
    BindingFactsService::new(view, spelling, lexical, facts, lookup, instruments)
}
