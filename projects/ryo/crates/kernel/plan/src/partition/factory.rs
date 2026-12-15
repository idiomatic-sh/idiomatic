//! Construct the component behind its contract.
use super::interface::PartitionServicePort;
use crate::partition::concepts::anchors::interface::AnchorsServicePort;
use crate::partition::concepts::crossings::interface::CrossingsServicePort;
use crate::partition::concepts::locality::interface::LocalityServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    locality: impl LocalityServicePort,
    relations: impl AnchorsServicePort,
    cuts: impl CrossingsServicePort,
) -> impl PartitionServicePort {
    super::service::PartitionService::new(instruments, locality, relations, cuts)
}
