//! Construct the component behind its contract.
use super::interface::PackServicePort;
use super::service::PackService;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl PackServicePort {
    PackService::new(instruments)
}
