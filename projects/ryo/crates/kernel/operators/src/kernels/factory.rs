//! Construct a kernel execution with the selected worker and its recorder.
use super::concepts::ordered_sets::interface::OrderedSetsServicePort;
use super::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use super::service::KernelExecutionService;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::{PlanInputs, RunServicePort};
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrow one frame for a complete invocation, including recursive producer requests.
pub(crate) fn new<'scope, 'r, I, O, D, Store, P, R>(
    owner: &'scope O,
    run: &'scope mut Evaluation<'r, D, Store, P, R>,
) -> impl KernelExecutionServicePort<'scope, 'r, Store = Store> + 'scope
where
    I: Instruments,
    O: ObservationServicePort<Kit = I>
        + KernelPrepareServicePort
        + UnaryBindingServicePort
        + PairedBindingServicePort
        + SelectionBindingServicePort,
    Store: Tables + 'r,
    D: RunServicePort<Store>,
    P: PlanInputs<Store>,
    R: Resources,
{
    let kit = owner.operation_observer();
    let evaluator = crate::run::concepts::evaluate::factory::new(kit.clone());
    let resolver = crate::run::concepts::inputs::factory::new(kit);
    let native = crate::run::concepts::native_keyed::factory::new(kit);
    let order = super::concepts::select_order::factory::new(kit);
    KernelExecutionService::new(kit, owner, evaluator, resolver, native, order, run)
}

impl<'scope, 'frame, S, T> OrderedSetsBindingServicePort<'scope, 'frame, S> for T
where
    S: Tables + 'frame,
    T: KernelExecutionServicePort<'scope, 'frame, Store = S>,
{
    fn ordered_sets(&mut self) -> impl OrderedSetsServicePort<'scope, 'frame, S> {
        super::concepts::ordered_sets::factory::new(self)
    }
}
