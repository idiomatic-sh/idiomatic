//! Lend the worker's frontier for one active worklist execution.
use super::interface::WorklistTraversalServicePort;
use super::schema::Traversal;
use super::service::WorklistTraversalService;

/// Preserve the allocated frontier storage across worker invocations.
pub(crate) fn new(frontier: &mut Traversal) -> impl WorklistTraversalServicePort + '_ {
    WorklistTraversalService::new(frontier)
}
