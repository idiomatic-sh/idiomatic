//! Bind the worker's resolution pass.
use super::interface::ModelResolutionServicePort;
use super::service::ModelResolutionService;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::ModelNamesServicePort;
use ryo_language::Instruments;

/// Keep the selected operations and recorder across files.
pub(crate) fn new<I>(
    lexical: impl ModelLexicalServicePort + Clone + Send + Sync + 'static,
    declarations: impl ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    definitions: impl ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    names: impl ModelNamesServicePort + Clone + Send + Sync + 'static,
    instruments: I,
) -> impl ModelResolutionServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    ModelResolutionService::new(lexical, declarations, definitions, names, instruments)
}
