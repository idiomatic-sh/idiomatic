//! Bind the live execution and its observer for one ordered operation.
use super::interface::OrderedSetsServicePort;
use super::service::OrderedSetsService;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The execution already owns both the selected worker and its exclusive output frame.
pub(crate) fn new<'scope, 'frame, S, T>(
    execution: &mut T,
) -> impl OrderedSetsServicePort<'scope, 'frame, S>
where
    S: Tables + 'frame,
    T: KernelExecutionServicePort<'scope, 'frame, Store = S>,
{
    let kit = execution.worker().operation_observer();
    OrderedSetsService::new(kit, execution)
}
