//! Construct a kernel execution with the selected worker and its recorder.
use super::interface::KernelExecutionServicePort;
use super::service::KernelExecutionService;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort as _;
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort;
use crate::kernels::concepts::kernel_projection::interface::KernelProjectionServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::partner_descent::interface::PartnerDescentServicePort;
use crate::kernels::concepts::partner_probe::interface::PartnerProbeServicePort;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrow one frame for a complete invocation, including recursive producer requests.
pub(crate) fn new<'scope, 'r, I, O, D, Store, P, R>(
    owner: &'scope O,
    run: &'scope mut Evaluation<'r, D, Store, P, R>,
) -> impl KernelExecutionServicePort<'scope, 'r, Store = Store, Worker = O>
+ KernelProjectionServicePort<Store>
+ KernelInputsServicePort<'r, Store, I>
+ KernelDispatchServicePort<'r, Store, I>
+ PartnerDescentServicePort<'r, Store>
+ PartnerProbeServicePort<'r, Store, I>
+ 'scope
where
    I: Instruments,
    O: ObservationServicePort<Kit = I>
        + KernelPrepareServicePort
        + WorkerPoliciesServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    Store: Tables + 'r,
    D: RunDriverServicePort<Store>,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    let kit = owner.operation_observer();
    let policies = owner.policies();
    KernelExecutionService::new(
        kit,
        owner,
        policies.evaluator(),
        policies.resolver(),
        policies.native(),
        policies.order(),
        run,
    )
}
