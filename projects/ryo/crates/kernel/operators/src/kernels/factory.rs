//! Construct a kernel execution with the selected worker and its recorder.

use crate::kernels::{
    concepts::kernel_execution::interface::KernelExecutionServicePort, types::Evaluation,
};
use crate::run::{concepts::resources::interface::Resources, interface::PlanInputs};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use crate::kernels::concepts::{
    paired_binding::interface::PairedBindingServicePort,
    selection_binding::interface::SelectionBindingServicePort,
    unary_binding::interface::UnaryBindingServicePort,
};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;

use crate::kernels::concepts::binding::interface::KernelPrepare;
use instrumentation::Instruments;
/// Borrow one frame for a complete invocation, including recursive producer requests.
pub(crate) fn new<'scope, 'r, I, O, D, Store, P, R>(
    owner: &'scope O,
    run: &'scope mut Evaluation<'r, D, Store, P, R>,
) -> impl KernelExecutionServicePort + 'scope
where
    I: Instruments,
    O: ObservationServicePort<Kit = I>
        + KernelPrepare
        + UnaryBindingServicePort
        + PairedBindingServicePort
        + SelectionBindingServicePort,
    Store: Tables + 'r,
    D: crate::run::interface::Run<Store>,
    P: PlanInputs<Store>,
    R: Resources,
{
    super::service::KernelExecutionService::new(owner.operation_observer(), owner, run)
}
