//! Bind declarations to the provider's selected model readers.
use super::service::ModelDeclarationsService;
use crate::domain::model_lexical::interface::ModelLexical;
use ryo_language::Instruments;

/// Retain the selected readers and recorder for the worker's lifetime.
pub(crate) const fn new<I, L>(lexical: L, instruments: I) -> ModelDeclarationsService<I, L>
where
    I: Instruments,
    L: ModelLexical,
{
    ModelDeclarationsService::new(lexical, instruments)
}
