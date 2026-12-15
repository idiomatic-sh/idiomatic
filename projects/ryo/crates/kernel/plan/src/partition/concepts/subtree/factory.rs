//! Construct the component behind its contract.
use super::interface::SubtreeServicePort;
use super::service::SubtreeService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl SubtreeServicePort {
    SubtreeService::new(instruments)
}
