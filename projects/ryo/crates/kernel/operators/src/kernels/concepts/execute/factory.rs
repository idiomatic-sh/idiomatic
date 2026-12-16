//! Bind standard dispatch to the current invocation.
use super::interface::ExecuteServicePort;
use super::service::ExecuteService;
use crate::kernels::concepts::execute_binding::interface::ExecuteBindingServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;

/// Reuse the invocation's worker observer without choosing a new policy.
pub(crate) fn new<'active, 'scope, 'frame, T>(
    execution: &'active mut T,
) -> impl ExecuteServicePort<'scope, 'frame, T::Store> + 'active
where
    T: KernelExecutionServicePort<'scope, 'frame>,
    'scope: 'active,
{
    ExecuteService::new(execution.worker().operation_observer(), execution)
}

impl<'scope, 'frame, T> ExecuteBindingServicePort<'scope, 'frame> for T
where
    T: KernelExecutionServicePort<'scope, 'frame>,
{
    fn standard<'a>(&'a mut self) -> impl ExecuteServicePort<'scope, 'frame, Self::Store> + 'a
    where
        'scope: 'a,
    {
        new(self)
    }
}
