//! Bind the worker's binding facts operations.

use super::interface::BindingFactsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lookup_path::interface::LookupPathServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    lexical: impl ModelLexical + Clone + Send + Sync + 'static,
    names: impl ModelNames + Clone + Send + Sync + 'static,
    facts: impl LexicalFactsServicePort + Clone + Send + Sync + 'static,
    lookup: impl LookupPathServicePort + Clone + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl BindingFactsServicePort + Clone + Send + Sync + 'static {
    super::service::BindingFactsService::new(lexical, names, facts, lookup, instruments)
}
