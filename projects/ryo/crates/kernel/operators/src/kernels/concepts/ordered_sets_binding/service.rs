//! Keep the selected paired-column operations and recorder across live frame bindings.
use super::interface::OrderedSetsBindingServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Share one observer between set membership, projection and publication.
#[derive(Clone)]
pub(super) struct OrderedSetsBindingService<I, B, W> {
    /// Instrument the complete operation.
    kit: I,
    /// Select columns for this factory's reader pairs.
    paired: B,
    /// Caller-selected output policy.
    writers: W,
}
impl<I: Instruments, B: PairedBindingServicePort, W: WritersServicePort>
    OrderedSetsBindingService<I, B, W>
{
    /// Keep the caller's set observer and paired-column operations.
    pub(super) const fn new(kit: I, paired: B, writers: W) -> Self {
        Self {
            kit,
            paired,
            writers,
        }
    }
}
impl<I: Instruments, B, W> ObservationServicePort for OrderedSetsBindingService<I, B, W> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.kit
    }
}
impl<I: Instruments, B: PairedBindingServicePort, W: WritersServicePort>
    OrderedSetsBindingServicePort for OrderedSetsBindingService<I, B, W>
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
        self.kit.measure_leaf(
            concat!(module_path!(), stringify!(::bind_sets)).into(),
            || {
                crate::kernels::concepts::ordered_sets::factory::new(
                    self,
                    &self.paired,
                    &self.writers,
                    frame,
                )
            },
        )
    }
}
