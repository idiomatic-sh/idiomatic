//! Select finite-order validation before opening a worklist.
use super::interface::WorklistLatticeServicePort;
use super::service::WorklistLatticeService;
use instrumentation::Instruments;

/// Keep the supplied observer for each borrowed session.
pub fn new<I>(kit: I) -> impl WorklistLatticeServicePort
where
    I: Instruments,
{
    WorklistLatticeService::new(kit)
}
