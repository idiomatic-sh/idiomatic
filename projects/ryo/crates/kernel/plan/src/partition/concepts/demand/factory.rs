//! Construct the component behind its contract.
use super::interface::DemandServicePort;
use super::service::DemandService;
use crate::partition::concepts::origin::interface::OriginServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    origins: impl OriginServicePort,
) -> impl DemandServicePort {
    DemandService::new(instruments, origins)
}
