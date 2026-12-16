//! Bind the selected native access strategy to a single evaluation.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select syntax rows through kind, field, element and span indexes.
pub trait NativeKeyedServicePort {
    /// Recorder selected by the composition root.
    type Kit: Instruments;
    /// Lend the selected recorder for the lifetime of the operation.
    fn observer(&self) -> &Self::Kit;
    /// Borrow the selected strategy and the active frame for one probe.
    type Probe<'a, 'p, D, S, P, R>: NativeProbeServicePort<S>
        + From<(&'a Self, &'a mut Evaluation<'p, D, S, P, R>)>
        + 'a
    where
        Self: 'a,
        'p: 'a,
        D: 'p,
        S: Tables + 'p,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}
