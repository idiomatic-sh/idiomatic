//! Bind definitions to the provider's selected model readers.

use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_lexical::interface::ModelLexical;

/// Retain the selected readers and recorder for the worker's lifetime.
pub(crate) const fn new<I, L, C>(
    lexical: L,
    declarations: C,
    instruments: I,
) -> super::service::ModelDefinitionsService<I, L, C>
where
    I: ryo_language::Instruments,
    L: ModelLexical,
    C: ModelDeclarationsServicePort,
{
    super::service::ModelDefinitionsService::new(lexical, declarations, instruments)
}
