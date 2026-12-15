//! Construct the component behind its contract.
use super::interface::AnchorsServicePort;
use super::service::AnchorsService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl AnchorsServicePort {
    AnchorsService::new(instruments)
}
