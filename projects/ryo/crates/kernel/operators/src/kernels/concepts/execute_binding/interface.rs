//! Borrow the worker context for a single standard operation.
use crate::kernels::concepts::execute::interface::ExecuteSessionServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The dispatch borrow ends before a suspended pull can re-enter the worker.
pub(crate) trait ExecuteBindingServicePort<'scope, 'frame>:
    KernelExecutionServicePort<'scope, 'frame>
{
    /// Keep the worker selection while lending the current invocation.
    fn standard<'a, 'p, 'r>(
        &'a mut self,
        primary: Option<&'a <Self::Store as Tables>::Reader<'p>>,
        extras: [Option<<Self::Store as Tables>::Reader<'r>>; 3],
    ) -> impl ExecuteSessionServicePort<'frame> + 'a
    where
        'scope: 'a,
        'p: 'a,
        'r: 'a,
        Self::Store: 'p + 'r,
        'frame: 'a;
}
