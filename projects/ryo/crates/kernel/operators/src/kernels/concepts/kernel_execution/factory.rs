//! Construct a kernel execution with the selected worker and its recorder.
use super::service::KernelExecutionService;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::kernel_projection::interface::KernelProjectionServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::evaluate::interface::EvaluateServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrow one frame for a complete invocation, including recursive producer requests.
pub(in crate::kernels) fn new<'scope, 'r, I, O, D, Store, P, R>(
    owner: &'scope O,
    evaluator: &'scope impl EvaluateServicePort,
    resolver: &'scope impl InputsServicePort,
    native: &'scope impl NativeKeyedServicePort,
    order: &'scope impl SelectOrderServicePort,
    run: &'scope mut Evaluation<'r, D, Store, P, R>,
) -> impl KernelExecutionServicePort<'scope, 'r, Store = Store>
+ KernelProjectionServicePort<Store>
+ 'scope
where
    I: Instruments,
    O: ObservationServicePort<Kit = I>
        + KernelPrepareServicePort
        + ExecutionBindingServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    Store: Tables + 'r,
    D: RunDriverServicePort<Store>,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    let kit = owner.operation_observer();
    KernelExecutionService::new(kit, owner, evaluator, resolver, native, order, run)
}
