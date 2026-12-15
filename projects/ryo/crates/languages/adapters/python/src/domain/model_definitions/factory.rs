//! Bind definitions to the provider's selected model readers.
use super::service::ModelDefinitionsService;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use ryo_language::Instruments;

/// Retain the selected readers and recorder for the worker's lifetime.
pub(crate) const fn new<I, L, C>(
    lexical: L,
    declarations: C,
    instruments: I,
) -> ModelDefinitionsService<I, L, C>
where
    I: Instruments,
    L: ModelLexical,
    C: ModelDeclarationsServicePort,
{
    ModelDefinitionsService::new(lexical, declarations, instruments)
}
