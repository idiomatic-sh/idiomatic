//! Construct the component behind its contract.
use super::interface::AnchorsServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl AnchorsServicePort {
    super::service::AnchorsService::new(instruments)
}
