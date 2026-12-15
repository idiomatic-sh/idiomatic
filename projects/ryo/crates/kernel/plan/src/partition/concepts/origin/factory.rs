//! Construct the component behind its contract.
use super::interface::OriginServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl OriginServicePort {
    super::service::OriginService::new(instruments)
}
