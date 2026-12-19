//! Select traversal measurement before opening a worker.
use super::interface::TraversalServicePort;
use super::service::TraversalService;
use instrumentation::Instruments;

/// Record ordered walks with the supplied observer.
pub fn new<I>(kit: I) -> impl TraversalServicePort<Policy = I>
where
    I: Instruments,
{
    TraversalService::new(kit)
}
