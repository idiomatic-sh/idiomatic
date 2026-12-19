//! Construct the component behind its contract.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::PartitionServicePort;
use super::service::PartitionService;
use crate::partition::concepts::anchors::interface::AnchorsServicePort;
use crate::partition::concepts::crossings::interface::CrossingsServicePort;
use crate::partition::concepts::locality::interface::LocalityServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    columns: impl ColumnsServicePort,
    instruments: impl Instruments,
    locality: impl LocalityServicePort,
    relations: impl AnchorsServicePort,
    cuts: impl CrossingsServicePort,
) -> impl PartitionServicePort {
    PartitionService::new(columns, instruments, locality, relations, cuts)
}
