//! Bind the worker's binding facts operations.

use super::interface::BindingFactsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lookup_path::interface::LookupPathServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;
use std::sync::Arc;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    lexical: impl ModelLexical + Send + Sync + 'static,
    names: impl ModelNames + Send + Sync + 'static,
    facts: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
    lookup: Arc<impl LookupPathServicePort + Send + Sync + 'static>,
    instruments: impl ryo_language::Instruments,
) -> impl BindingFactsServicePort + Send + Sync + 'static {
    super::service::BindingFactsService::new(lexical, names, facts, lookup, instruments)
}
