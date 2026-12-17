//! Configure the worker's execution binding before opening a frame.
use super::service::KernelExecutionService;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use instrumentation::Instruments;

/// Measure each handoff with the selected observer.
pub fn new<I>(kit: I) -> impl ExecutionBindingServicePort<Kit = I>
where
    I: Instruments,
{
    KernelExecutionService::new(kit)
}
