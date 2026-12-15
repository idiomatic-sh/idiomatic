//! Construct the component behind its contract.
use super::interface::SubtreeServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl SubtreeServicePort {
    super::service::SubtreeService::new(instruments)
}
