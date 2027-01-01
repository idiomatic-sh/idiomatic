//! Factory constructing the profiled `BranchServicePort` implementation.

use super::interface::BranchServicePort;
use super::service::BranchService;
use instrumentation::Instruments;

/// Construct the profiled branch grafting service.
#[must_use = "call BranchServicePort::graft on the returned service"]
pub const fn new<I>(instruments: I) -> impl BranchServicePort
where
    I: Instruments,
{
    BranchService::new(instruments)
}
