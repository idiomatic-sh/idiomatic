//! Keep the selected paired-column operations and recorder across live frame bindings.
use super::interface::OrderedSetsBindingServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Share one observer between set membership, projection and publication.
#[derive(Clone)]
pub(super) struct OrderedSetsBindingService<I, B> {
    /// Instrument the complete operation.
    kit: I,
    /// Select columns for this factory's reader pairs.
    paired: B,
}
impl<I: Instruments, B: PairedBindingServicePort> OrderedSetsBindingService<I, B> {
    /// Keep the caller's set observer and paired-column operations.
    pub(super) const fn new(kit: I, paired: B) -> Self {
        Self { kit, paired }
    }
}
impl<I: Instruments, B> ObservationServicePort for OrderedSetsBindingService<I, B> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.kit
    }
}
impl<I: Instruments, B: PairedBindingServicePort> OrderedSetsBindingServicePort
    for OrderedSetsBindingService<I, B>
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
        crate::kernels::concepts::ordered_sets::factory::new(self, &self.paired, frame)
    }
}
