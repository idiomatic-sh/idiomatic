//! Lend the worker's frontier for one active worklist execution.
use super::interface::WorklistTraversalServicePort;
use super::schema::Traversal;
use super::service::WorklistTraversalService;
use instrumentation::Instruments;

/// Preserve the allocated frontier storage across worker invocations.
pub(crate) fn new<'a, I>(
    kit: &'a I,
    frontier: &'a mut Traversal,
) -> impl WorklistTraversalServicePort + 'a
where
    I: Instruments,
{
    WorklistTraversalService::new(kit, frontier)
}
