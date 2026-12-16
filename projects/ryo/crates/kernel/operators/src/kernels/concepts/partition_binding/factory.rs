//! Bind the recorder for partition checks and filtering.
use super::interface::PartitionBindingServicePort;
use super::service::PartitionBindingService;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// Select the partition policy before borrowing file state.
pub fn new<I>(
    kit: I,
    writers: impl WritersServicePort + Clone + Send + Sync,
) -> impl PartitionBindingServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    PartitionBindingService::new(kit, writers)
}
