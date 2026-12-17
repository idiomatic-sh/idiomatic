//! Construct the component behind its contract.
use crate::partition::concepts::anchors::interface::AnchorsServicePort;

use super::interface::CrossingsServicePort;
use super::service::CrossingsService;
use crate::partition::concepts::columns::interface::ColumnsServicePort;
use crate::partition::concepts::filters::interface::FiltersServicePort;
use crate::partition::concepts::partition_demand::interface::PartitionDemandServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    anchors: impl AnchorsServicePort,
    instruments: impl Instruments,
    demand: impl PartitionDemandServicePort,
    subjects: impl ColumnsServicePort,
    filters: impl FiltersServicePort,
) -> impl CrossingsServicePort {
    CrossingsService::new(anchors, instruments, demand, subjects, filters)
}
