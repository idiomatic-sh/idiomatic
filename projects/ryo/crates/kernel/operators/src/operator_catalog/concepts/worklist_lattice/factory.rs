//! Select finite-order validation before opening a worklist.
use super::interface::WorklistLatticeServicePort;
use super::service::WorklistLatticeService;
use instrumentation::Instruments;

/// Keep the supplied observer as the policy for each borrowed session.
pub fn new<I>(kit: I) -> impl WorklistLatticeServicePort<Policy = I>
where
    I: Instruments,
{
    WorklistLatticeService::new(kit)
}
