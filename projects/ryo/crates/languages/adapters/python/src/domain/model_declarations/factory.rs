//! Bind the worker's declarations pass.
use super::interface::ModelDeclarationsServicePort;
use super::service::ModelDeclarationsService;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use ryo_language::Instruments;

/// Keep the selected operations and recorder across files.
pub(crate) fn new<I>(
    lexical: impl ModelLexicalServicePort + Clone + Send + Sync + 'static,
    instruments: I,
) -> impl ModelDeclarationsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    ModelDeclarationsService::new(lexical, instruments)
}
