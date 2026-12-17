//! Retain the activation observer supplied by the composition root.
use super::interface::ActiveKernelServicePort;
use super::service::ActiveKernelService;
use instrumentation::Instruments;

/// Each invocation borrows this policy for the lifetime of the step.
pub fn new<I: Instruments>(kit: I) -> impl ActiveKernelServicePort<Kit = I> {
    ActiveKernelService::new(kit)
}
