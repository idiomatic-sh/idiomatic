//! Cache prepared worker steps and release temporary results.
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::run::types::WorkerStorage;
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Retain worker-local steps and manage intermediate results during evaluation.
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
