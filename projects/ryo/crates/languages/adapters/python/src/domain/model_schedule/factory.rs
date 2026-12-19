//! Bind the worker's schedule pass.
use super::interface::ModelScheduleServicePort;
use super::service::ModelScheduleService;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use ryo_language::Instruments;

/// Keep the selected operations and recorder across files.
pub(crate) fn new<I>(
    lexical: impl ModelLexicalServicePort + Clone + Send + Sync + 'static,
    definitions: impl ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    instruments: I,
) -> impl ModelScheduleServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    ModelScheduleService::new(lexical, definitions, instruments)
}
