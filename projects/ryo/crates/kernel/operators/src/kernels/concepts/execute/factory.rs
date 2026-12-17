//! Bind standard dispatch to the current invocation.
use super::interface::ExecuteServicePort;
use super::service::ExecuteService;
use crate::kernels::concepts::traversal::interface::TraversalServicePort;
use instrumentation::Instruments;

/// Retain the worker observer and the independently supplied traversal.
pub fn new(kit: impl Instruments, traversal: impl TraversalServicePort) -> impl ExecuteServicePort {
    ExecuteService::new(kit, traversal)
}
