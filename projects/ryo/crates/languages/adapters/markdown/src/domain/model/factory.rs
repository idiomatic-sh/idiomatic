//! Construct the component behind its contract.
use super::interface::ModelServicePort;
use super::service::ModelService;
use ryo_language::Instruments;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(instruments: I) -> impl ModelServicePort
where
    I: Instruments,
{
    ModelService::new(instruments)
}
