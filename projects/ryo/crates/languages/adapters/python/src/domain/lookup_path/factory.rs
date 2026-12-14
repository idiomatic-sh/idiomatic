//! Bind the worker's lookup path operations.

use super::interface::LookupPathServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;
use std::sync::Arc;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    lexical: impl ModelLexical + Send + Sync + 'static,
    names: impl ModelNames + Send + Sync + 'static,
    facts: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
    declarations: impl ModelDeclarationsServicePort + Send + Sync + 'static,
    definitions: impl ModelDefinitionsServicePort + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl LookupPathServicePort + Send + Sync + 'static {
    super::service::LookupPathService::new(
        lexical,
        names,
        facts,
        declarations,
        definitions,
        instruments,
    )
}
