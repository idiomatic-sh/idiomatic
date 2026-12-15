//! Construct the component behind its contract.
use super::interface::StateServicePort;
use super::service::StateService;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl StateServicePort + Clone {
    StateService::new(instruments)
}
