//! Demand-driven early empty decisions.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use crate::stops::concepts::decision::interface::DecisionServicePort;

use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Checks whether a node is already known empty in the current file.
pub trait StopsServicePort<S: WorkerTablesServicePort>: Send + Sync {
    /// Scalar vocabulary selected for this worker.
    type Selection;
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Borrow one worker frame and its file inputs for the duration of a stop check.
    fn for_file<'a, P, R>(
        &'a self,
        buffers: &'a mut FileBuffers<S>,
        inputs: &'a P,
        resources: &'a mut R,
    ) -> impl DecisionServicePort + 'a
    where
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}
