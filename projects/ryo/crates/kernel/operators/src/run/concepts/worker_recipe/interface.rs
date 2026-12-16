//! Cache prepared worker steps and release temporary results.
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::run::types::{FileBuffers, Publication};
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Retain worker-local steps and manage intermediate results during evaluation.
pub trait WorkerRecipeServicePort: ObservationServicePort {
    /// Borrow this worker and one frame together for a sequence of recipe operations.
    type Session<'a, S>: RecipeSessionServicePort<S> + From<(&'a Self, &'a mut FileBuffers<S>)>
    where
        Self: 'a,
        S: Tables + 'a;
}

/// Only the worker that owns this session can read or replace its prepared steps.
pub trait RecipeSessionServicePort<S: Tables> {
    /// Return a cached shared or worker-local step recipe if already prepared, ensuring the output shape exists.
    fn cached_recipe(&mut self, id: PlanNodeId, node: &BoundNode) -> Option<Arc<PreparedStep>>;
    /// Store a freshly prepared worker-local step recipe and ensure its output shape is prepared.
    ///
    /// # Errors
    /// Returns a worker fault if the prepared step cannot be retained.
    fn store_recipe(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        step: PreparedStep,
    ) -> Result<Arc<PreparedStep>, OperatorFault>;
    /// Count rows produced by an evaluation output before publishing it into the frame.
    fn output_rows(&self, output: &Publication<S::Table>) -> RowCount;
    /// Release temporary tables accumulated since `mark`.
    fn release_temporaries(&mut self, mark: Count);
}
