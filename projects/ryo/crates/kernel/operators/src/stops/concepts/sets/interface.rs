//! Determine whether tree kinds rule out every row.
use crate::compare::types::Scalar;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::types::FileBuffers;
use crate::stops::types::StopAnswer;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Rule out positive syntax-kind tests using the current file's vocabulary.
pub(in crate::stops) trait SetsServicePort {
    /// Evaluate positive kind equality, disjunction, or set membership leaves against `kinds_present()`.
    fn excludes_kinds<S>(
        &self,
        program: &PreparedProgram,
        buffers: &FileBuffers<S>,
        bound: &BoundNode,
        inputs: &impl PlanInputsServicePort<S>,
        test: &Scalar,
    ) -> StopAnswer
    where
        S: Tables;
}
