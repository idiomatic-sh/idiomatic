//! Bind declarations to the provider's selected model readers.

use crate::domain::model_lexical::interface::ModelLexical;

/// Retain the selected readers and recorder for the worker's lifetime.
pub(crate) const fn new<I, L>(
    lexical: L,
    instruments: I,
) -> super::service::ModelDeclarationsService<I, L>
where
    I: ryo_language::Instruments,
    L: ModelLexical,
{
    super::service::ModelDeclarationsService::new(lexical, instruments)
}
