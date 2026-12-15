//! Construct the component behind its contract.
use super::interface::DemandServicePort;
use crate::partition::concepts::origin::interface::OriginServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    origins: impl OriginServicePort,
) -> impl DemandServicePort {
    super::service::DemandService::new(instruments, origins)
}
