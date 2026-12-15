//! Demand-driven early empty decisions.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Checks whether a node is already known empty in the current file.
pub trait StopsServicePort<S: WorkerTablesServicePort>: Send + Sync {
    /// Scalar vocabulary selected for this worker.
    type Selection;
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Decide whether execution can stop before making any producer.
    fn stopped<P, R>(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &mut P,
        resources: &mut R,
    ) -> StopAnswer
    where
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}
