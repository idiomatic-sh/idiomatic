//! Bind the worker's lexical pass.
use super::interface::ModelLexicalServicePort;
use super::service::ModelLexicalService;
use crate::domain::model_names::interface::InternNamesServicePort;
use ryo_language::Instruments;

/// Keep the selected operations and recorder across files.
pub(crate) fn new<I>(
    names: impl InternNamesServicePort + Clone,
    instruments: I,
) -> impl ModelLexicalServicePort + Clone
where
    I: Instruments,
{
    ModelLexicalService::new(names, instruments)
}
