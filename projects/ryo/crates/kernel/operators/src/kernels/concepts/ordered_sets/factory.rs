//! Keep the selected paired-column operations and recorder across live frame bindings.
use super::interface::OrderedSetsServicePort;
use super::service::OrderedSetsService;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrow the worker's selected operations for the lifetime of one frame.
pub(crate) fn new<'scan, 'frame, I, O, B, D, S, P, R>(
    owner: &'scan O,
    paired: &'scan B,
    writers: &'scan impl WritersServicePort,
    frame: &'scan mut Evaluation<'frame, D, S, P, R>,
) -> impl OrderedSetsServicePort<'scan, 'frame, S> + 'scan
where
    I: Instruments + 'scan,
    O: ObservationServicePort<Kit = I>,
    B: PairedBindingServicePort,
    S: Tables + 'frame,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    OrderedSetsService::new(owner.operation_observer(), owner, paired, writers, frame)
}
