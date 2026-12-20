//! Port for registering shared crossing outputs, staging carry batches, and filtering crossing tables.

use super::types::{
    BatchPopulation, CarryBatch, CrossingFilterOutcome, CrossingKeyFilter, CrossingLookup,
    CrossingNodePositions, CrossingOutput, CrossingRegistry, CrossingSlot, KeyWordTest,
    NodeColumnLookup, NodeColumnRole, SharedCarry, StageCarry,
};
use crate::scan::types::{CarriedBlock, CarriedInput};
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::{BoundKey, BoundPrograms};
use ryo_relations::catalog::types::NodeExtent;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{Position, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::FileColumns;

/// Registers shared crossing outputs of split bindings and coordinates per-file carry batching.
pub trait CrossingOriginsServicePort: Send + Sync {
    /// Register the shared crossing outputs of a split binding.
    fn register(
        &self,
        registry: &mut CrossingRegistry,
        bound: &BoundPrograms,
        binding: BindingNumber,
    );
    /// Look up the shared [`CrossingOutput`] registered for `slot`.
    fn output_of(&self, registry: &CrossingRegistry, slot: CrossingSlot) -> CrossingLookup;
    /// Look up an already-staged unrestricted [`CarriedInput`] for `output`.
    fn shared_input<T>(&self, batch: &CarryBatch<T>, output: CrossingOutput) -> SharedCarry;
    /// Record an unrestricted registered crossing that evaluated to zero rows.
    fn record_shared_empty<T>(&self, batch: &mut CarryBatch<T>, output: CrossingOutput);
    /// Stage one crossing's table into `batch` with explicit ownership discipline.
    fn stage_entry<T>(
        &self,
        batch: &mut CarryBatch<T>,
        entry: StageCarry<'_, T>,
        next_block: &mut CarriedBlock,
    ) -> CarriedInput;
    /// Report whether any non-empty carried block was staged in `batch`.
    fn population<T>(&self, batch: &CarryBatch<T>) -> BatchPopulation;
    /// Find a `CellKind::Node` column matching `role` in `shape`.
    fn find_node_column(&self, shape: &Shape, role: NodeColumnRole) -> NodeColumnLookup;
    /// Exclusive upper bound on tree node positions visible under `extent`.
    fn extent_limit(&self, tree: &FileColumns, extent: NodeExtent) -> Position;
    /// Strict ancestors of `seeds` strictly below `limit`, returned sorted and distinct.
    fn ancestors_of(
        &self,
        tree: &FileColumns,
        seeds: &[Position],
        limit: Position,
    ) -> CrossingNodePositions;
    /// Bind the worker store reader and write buffer for crossing table reads and filtering.
    type Tables<'a, W, S>: From<(&'a Self, &'a S, &'a mut W)> + CrossingTablesServicePort<S>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a,
        S: Tables + 'a;
}

/// Store-bound crossing table reads, filtering, and owned table release.
pub trait CrossingTablesServicePort<S: Tables> {
    /// Check a table handle's row count by consulting the bound store reader.
    fn table_row_count(&self, table: &S::Table) -> RowCount;
    /// Extract node positions `< limit` from `column` of `table` on rows matching all `key_words`.
    fn extract_filtered_node_ids(
        &self,
        table: &S::Table,
        rows: RowCount,
        column: ColumnNumber,
        key_words: &[KeyWordTest],
        limit: Position,
    ) -> CrossingNodePositions;
    /// Filter `table` to rows satisfying `key_filter` and disjunctive `bound_keys`.
    fn filter_crossing_table(
        &mut self,
        shape: &Shape,
        table: S::Table,
        total_rows: RowCount,
        key_filter: CrossingKeyFilter<'_>,
        bound_keys: &[BoundKey],
    ) -> CrossingFilterOutcome<S::Table>;
    /// Release every newly materialized (`Owned`) carried table in `batch` back to the write buffer.
    fn release_owned(&mut self, batch: CarryBatch<S::Table>);
}
