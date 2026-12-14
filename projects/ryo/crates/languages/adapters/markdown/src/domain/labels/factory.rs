//! Construct the component behind its contract.

use super::interface::LabelsServicePort;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(instruments: I) -> impl LabelsServicePort
where
    I: ryo_language::Instruments,
{
    super::service::LabelsService::new(instruments)
}
