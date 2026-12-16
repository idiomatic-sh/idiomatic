//! Bind a worker and the physical readers opened for its current traversal.
use super::interface::TraversalServicePort;
use super::service::TraversalService;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Retain this execution's selected bindings, including its observer.
pub(crate) fn new<'a, 'p, 'r, 'scope, 'frame, T, S>(
    execution: &'a mut T,
    primary: Option<&'a S::Reader<'p>>,
    extras: [Option<S::Reader<'r>>; 3],
) -> impl TraversalServicePort + 'a
where
    'p: 'a,
    'r: 'a,
    'scope: 'a,
    'frame: 'a,
    S: Tables + 'frame + 'p + 'r,
    T: KernelExecutionServicePort<'scope, 'frame, Store = S>,
{
    let worker = execution.worker();
    TraversalService::new(
        worker.operation_observer(),
        worker,
        execution.frame(),
        primary,
        extras,
    )
}
