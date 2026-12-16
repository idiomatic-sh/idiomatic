//! Select frontier scheduling before opening a worklist.
use super::interface::WorklistTraversalServicePort;
use super::service::WorklistTraversalService;
use instrumentation::Instruments;

/// Keep the supplied observer as the policy for each borrowed session.
pub fn new<I>(kit: I) -> impl WorklistTraversalServicePort<Policy = I>
where
    I: Instruments,
{
    WorklistTraversalService::new(kit)
}
