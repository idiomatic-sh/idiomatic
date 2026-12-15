//! Persist completed outputs in their declared scope.
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::prepare::types::StepScope;
use crate::run::schema::SlotReplacement;
use crate::run::types::Publication;
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::run::types::{FrameSlot, WorkerStorage};
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Store a worker result in its request or file frame.
pub trait EvaluateServicePort {
    /// Keep the node result in its declared scope.
    /// Overwriting an already-populated slot (e.g. a worklist re-seed) advances `known_epoch` in O(1).
    fn install<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        node: PlanNodeId,
        publication: Publication<S::Table>,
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

/// Replace frame slots and release owned tables through this worker's selected store.
pub(crate) trait FrameStorageServicePort: Tables + Sized {
    /// Count a completed or gated-empty evaluation, recording the node only on its first run.
    fn count_run(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
    );
    /// Invalidate restricted results and their stops without marking static last use.
    fn clear_temporary_subgraph(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        nodes: &[PlanNodeId],
    );
    /// Evict a node only if it still owns its slot, returning owned tables to this worker.
    fn release_frame_slot(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
    );
    /// Sparsely release only the physical file-local frame slots written during the current file,
    /// keeping the `frame` buffer intact to avoid per-file full-length clears and resizes.
    fn clear_dirty(&mut self, state: &mut WorkerStorage<Self::Table, Self::Prepared>);
    /// Return uniquely owned request-wide constant storage to this worker.
    fn clear_constants(&mut self, state: &mut WorkerStorage<Self::Table, Self::Prepared>);
    /// Replace one file-local frame entry at physical `slot` and record it in `dirty` at most once per file.
    fn replace_frame(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        slot: FrameSlot,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement;
    /// Replace one request-wide constant without stranding the previous table.
    fn replace_constant(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement;
}
