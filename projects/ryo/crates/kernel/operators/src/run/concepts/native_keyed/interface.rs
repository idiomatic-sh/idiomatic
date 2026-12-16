//! Bind the selected native access strategy to a single evaluation.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select syntax rows through kind, field, element and span indexes.
pub trait NativeKeyedServicePort {
    /// Use this invocation's inputs, retained outputs and accounting for one probe.
    fn bind<'a, D, S, P, R>(
        &'a self,
        run: &'a mut Evaluation<'_, D, S, P, R>,
    ) -> impl NativeProbeServicePort<S> + 'a
    where
        S: Tables,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}
