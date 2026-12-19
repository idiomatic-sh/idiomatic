//! Construct the component behind its contract.
use super::interface::LabelsServicePort;
use super::service::LabelsService;
use ryo_language::Instruments;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(instruments: I) -> impl LabelsServicePort
where
    I: Instruments,
{
    LabelsService::new(instruments)
}
