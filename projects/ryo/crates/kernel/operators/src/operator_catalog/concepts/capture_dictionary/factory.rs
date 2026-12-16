//! Resolve a file or dictionary entry and intern its selected captures.
use super::interface::CaptureDictionaryServicePort;
use super::service::CaptureDictionaryService;
use crate::operator_catalog::concepts::capture_walk::interface::CaptureWalkServicePort as CaptureTraversal;
use instrumentation::Instruments;

/// Bind the worker selection for all subsequent loans.
pub fn new<I, T>(
    instruments: I,
    traversal: T,
) -> impl CaptureDictionaryServicePort<Kit = I, Traversal = T> + Clone + Send + Sync
where
    I: Instruments,
    T: CaptureTraversal + Clone + Send + Sync,
{
    CaptureDictionaryService::new(instruments, traversal)
}
