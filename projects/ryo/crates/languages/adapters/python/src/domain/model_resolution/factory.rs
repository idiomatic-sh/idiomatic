//! Bind resolution to the provider's selected model readers.
use super::service::ModelResolutionService;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;
use ryo_language::Instruments;

/// Retain the selected readers and recorder for the worker's lifetime.
pub(crate) const fn new<I, L, C, D, N>(
    lexical: L,
    declarations: C,
    definitions: D,
    names: N,
    instruments: I,
) -> ModelResolutionService<I, L, C, D, N>
where
    I: Instruments,
    L: ModelLexical,
    C: ModelDeclarationsServicePort,
    D: ModelDefinitionsServicePort,
    N: ModelNames,
{
    ModelResolutionService::new(lexical, declarations, definitions, names, instruments)
}
