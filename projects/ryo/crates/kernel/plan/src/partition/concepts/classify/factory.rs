//! Construct the component behind its contract.
use super::interface::ClassifyServicePort;
use super::service::ClassifyService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl ClassifyServicePort {
    ClassifyService::new(instruments)
}
