//! Bind the worker's definitions pass.
use super::interface::ModelDefinitionsServicePort;
use super::service::ModelDefinitionsService;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::ModelNamesServicePort;
use ryo_language::Instruments;

/// Keep the selected operations and recorder across files.
pub(crate) fn new<I>(
    lexical: impl ModelLexicalServicePort + Clone + Send + Sync + 'static,
    declarations: impl ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    names: impl ModelNamesServicePort + Clone + Send + Sync + 'static,
    instruments: I,
) -> impl ModelDefinitionsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    ModelDefinitionsService::new(lexical, declarations, names, instruments)
}
