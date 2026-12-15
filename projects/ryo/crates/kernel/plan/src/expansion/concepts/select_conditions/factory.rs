//! Construct the component behind its contract.
use super::interface::SelectConditionsServicePort;
use super::service::SelectConditionsService;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl SelectConditionsServicePort + Clone {
    SelectConditionsService::new(instruments)
}
