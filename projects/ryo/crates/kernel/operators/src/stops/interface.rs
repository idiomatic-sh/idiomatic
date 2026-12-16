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
    /// Borrow one worker frame and its file inputs for the duration of a stop check.
    fn bind<'a, P, R>(
        policy: &'a Self,
        buffers: &'a mut FileBuffers<S>,
        inputs: &'a P,
        resources: &'a mut R,
    ) -> impl StopDecisionServicePort + 'a
    where
        S: 'a,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}

/// Query an open file without exposing the recursion or memoization strategy.
pub trait StopDecisionServicePort {
    /// Check whether this node can be skipped without demanding its inputs.
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer;
}
