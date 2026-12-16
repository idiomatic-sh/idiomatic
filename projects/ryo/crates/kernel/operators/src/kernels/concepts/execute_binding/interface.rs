//! Borrow the worker context for a single standard operation.
use crate::kernels::concepts::execute::interface::ExecuteServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;

/// The dispatch borrow ends before a suspended pull can re-enter the worker.
pub(crate) trait ExecuteBindingServicePort<'scope, 'frame>:
    KernelExecutionServicePort<'scope, 'frame>
{
    /// Keep the worker selection while lending the current invocation.
    fn standard<'a>(&'a mut self) -> impl ExecuteServicePort<'scope, 'frame, Self::Store> + 'a
    where
        'scope: 'a;
}
