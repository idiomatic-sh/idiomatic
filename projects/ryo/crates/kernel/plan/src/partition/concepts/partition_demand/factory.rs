//! Construct the component behind its contract.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::PartitionDemandServicePort;
use super::service::PartitionDemandService;
use crate::partition::concepts::origin::interface::OriginServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    columns: impl ColumnsServicePort,
    instruments: impl Instruments,
    origins: impl OriginServicePort,
) -> impl PartitionDemandServicePort {
    PartitionDemandService::new(columns, instruments, origins)
}
