//! Bind the worker's lookup path operations.

use super::interface::LookupPathServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::model_declarations::interface::ModelDeclarations;
use crate::domain::model_definitions::interface::ModelDefinitions;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    lexical: impl ModelLexical + Clone + Send + Sync + 'static,
    names: impl ModelNames + Clone + Send + Sync + 'static,
    facts: impl LexicalFactsServicePort + Clone + Send + Sync + 'static,
    declarations: impl ModelDeclarations + Clone + Send + Sync + 'static,
    definitions: impl ModelDefinitions + Clone + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl LookupPathServicePort + Clone + Send + Sync + 'static {
    super::service::LookupPathService::new(
        lexical,
        names,
        facts,
        declarations,
        definitions,
        instruments,
    )
}
