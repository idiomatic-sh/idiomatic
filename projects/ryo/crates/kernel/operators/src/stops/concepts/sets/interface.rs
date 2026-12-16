//! Decide whether known tree vocabulary or filled facts exclude a predicate.
use crate::compare::types::Scalar;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::types::FileBuffers;
use crate::stops::types::{FactPredicate, StopAnswer};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Inspect only the read-only inputs already supplied by the active worker.
pub trait SetsServicePort {
    /// Evaluate positive kind tests against the current tree vocabulary.
    fn excludes_kinds(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        test: &Scalar,
    ) -> StopAnswer;
    /// Check known rows and native field names without requesting a fill.
    fn excludes_facts(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        predicate: FactPredicate<'_>,
    ) -> StopAnswer;
}

/// Borrow the current frame only while inspecting a predicate.
pub trait SetsBindingServicePort: Send + Sync {
    /// Probe the current tree and filled relations.
    type Probe<'a, S, P>: SetsServicePort + From<(&'a Self, &'a FileBuffers<S>, &'a P)> + 'a
    where
        Self: 'a,
        S: WorkerTablesServicePort + 'a,
        P: PlanInputsServicePort<S> + 'a;
}
