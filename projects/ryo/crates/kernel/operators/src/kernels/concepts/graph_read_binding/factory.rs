//! Bind graph reads to the observer selected by the caller.
use super::interface::GraphReadBindingServicePort;
use super::service::GraphReadBindingService;
use instrumentation::Instruments;

/// Read physical graph columns with the caller's instruments.
pub fn new<I>(kit: I) -> impl GraphReadBindingServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    GraphReadBindingService::new(kit)
}
