//! Select a read-only probe without copying any mutable worker state.
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::types::FileBuffers;
use crate::stops::concepts::sets::interface::SetsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Borrow the current frame only while inspecting a predicate.
pub(crate) trait SetsBindingServicePort<S: WorkerTablesServicePort> {
    /// Bind the selected probe to the current tree and filled relations.
    fn sets<'a>(
        &'a self,
        buffers: &'a FileBuffers<S>,
        inputs: &'a impl PlanInputsServicePort<S>,
    ) -> impl SetsServicePort + 'a;
}
