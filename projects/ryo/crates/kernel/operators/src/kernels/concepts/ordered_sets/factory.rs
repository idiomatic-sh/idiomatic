//! Keep the selected paired-column operations and recorder across live frame bindings.
use super::interface::OrderedSetsServicePort;
use super::service::OrderedSetsService;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind ordered operations to the caller's column implementation and observer.
pub fn new<I, B>(kit: I, paired: B) -> impl OrderedSetsBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
    B: PairedBindingServicePort + Clone + Send + Sync,
{
    OrderedSetsFactory { kit, paired }
}

/// Share one observer between set membership, projection and publication.
#[derive(Clone)]
struct OrderedSetsFactory<I, B> {
    /// Instrument the complete operation.
    kit: I,
    /// Select columns for this factory's reader pairs.
    paired: B,
}
impl<I: Instruments, B> ObservationServicePort for OrderedSetsFactory<I, B> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.kit
    }
}
impl<I: Instruments, B: PairedBindingServicePort> OrderedSetsBindingServicePort
    for OrderedSetsFactory<I, B>
{
    fn bind_sets<'scan, 'frame, D, S, P, R>(
        &'scan self,
        frame: &'scan mut Evaluation<'frame, D, S, P, R>,
    ) -> impl OrderedSetsServicePort<'scan, 'frame, S> + 'scan
    where
        S: Tables + 'frame,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        OrderedSetsService::new(self, &self.paired, frame)
    }
}
