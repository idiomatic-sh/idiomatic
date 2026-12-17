//! Open the selected execution for private operation tests.
use super::interface::KernelExecutionServicePort;
use super::service::KernelExecutionService;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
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
use crate::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::run_driver::interface::RunDriverServicePort;
use instrumentation::Instruments;
use instrumentation::recording::Recorder;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrow one frame for a complete invocation, including recursive producer requests.
pub(in crate::kernels) fn open<'scope, 'r, I, O, D, Store, P, R>(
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
        + WorkerPoliciesServicePort<
            Policies: ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>,
        > + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    Store: Tables + 'r,
    D: RunDriverServicePort<Store>,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    KernelExecutionService::from((owner.policies().execution(), owner, run))
}

#[test]
fn each_execution_binding_retains_its_own_recorder() {
    let first = Recorder::default();
    let second = Recorder::default();
    let active = super::factory::new(ScanRecorder {
        scope: "active",
        events: first.clone(),
    });
    let idle = super::factory::new(ScanRecorder {
        scope: "idle",
        events: second.clone(),
    });
    let point = "kernel.binding";
    active.observer().measure_leaf(point.into(), || ());
    assert_eq!(first, Calls(point, 1));
    assert_eq!(second, Calls(point, 0));
    idle.observer().measure_leaf(point.into(), || ());
    assert_eq!(first, Calls(point, 1));
    assert_eq!(second, Calls(point, 1));
}
