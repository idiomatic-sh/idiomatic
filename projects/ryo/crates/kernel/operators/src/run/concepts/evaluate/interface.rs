//! Persist completed outputs in their declared scope.
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::prepare::types::StepScope;
use crate::run::types::WorkerStorage;
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Store a worker result in its request or file frame.
pub(crate) trait EvaluateServicePort {
    /// Keep the node result in its declared scope.
    /// Overwriting an already-populated slot (e.g. a worklist re-seed) advances `known_epoch` in O(1).
    fn install<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        node: PlanNodeId,
        value: NodeTable<TableHandle<S::Table>>,
        scope: StepScope,
    ) where
        S: Tables;
}

/// Worker operations using the selected table store and retained frame data.
pub(crate) trait WorkerRecipeServicePort: Tables + Sized {
    /// Return a cached shared or worker-local step recipe if already prepared, ensuring the output shape exists.
    fn cached_recipe(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        id: PlanNodeId,
        node: &BoundNode,
    ) -> Option<Arc<PreparedStep>>;
    /// Store a freshly prepared worker-local step recipe and ensure its output shape is prepared.
    fn store_recipe(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        id: PlanNodeId,
        node: &BoundNode,
        step: PreparedStep,
    ) -> Result<Arc<PreparedStep>, OperatorFault>;
    /// Count rows produced by an evaluation output before publishing it into the frame.
    fn output_rows(&self, output: &NodeTable<TableHandle<Self::Table>>) -> RowCount;
    /// Release temporary tables accumulated since `mark`.
    fn release_temporaries(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        mark: Count,
    );
}
