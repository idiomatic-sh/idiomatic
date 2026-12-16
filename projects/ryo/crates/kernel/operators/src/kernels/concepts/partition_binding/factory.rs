//! Bind the recorder for partition checks and filtering.
use super::interface::PartitionBindingServicePort;
use super::service::PartitionBindingService;
use instrumentation::Instruments;

/// Select the partition policy before borrowing file state.
pub fn new<I>(kit: I) -> impl PartitionBindingServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    PartitionBindingService::new(kit)
}
