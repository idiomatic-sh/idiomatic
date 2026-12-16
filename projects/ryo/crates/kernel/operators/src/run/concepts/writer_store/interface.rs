//! Prepare worker table shapes and open writers for output and temporary rows.
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::{NodeTable, PreparedShapeId, TableHandle, WorkerStorage, WriterSlot};
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Allocate and finish worker outputs using retained, deduplicated shapes.
pub(crate) trait WriterStoreServicePort: Tables + Sized {
    /// Borrow the selected store together with its worker's reusable writer state.
    type Session<'a>: WriterSessionServicePort<'a, Self>
        + From<(
            &'a mut Self,
            &'a mut WorkerStorage<Self::Table, Self::Prepared>,
        )>
    where
        Self: 'a;
    /// Retain populated output for its consumer. Recycle an opened empty table immediately.
    /// Every store uses this ownership rule. The selected store controls reads and recycling.
    #[must_use = "install the published table in the current output slot"]
    fn publish_output(&mut self, value: Option<Self::Table>)
    -> NodeTable<TableHandle<Self::Table>>;
    /// Return a partial table to its writer's store when the operation refused it.
    fn finish_output(
        &mut self,
        writer: Self::Writer,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault>;
}

/// The matching store and cached schema for one pending lazy output.
pub(crate) struct PreparedOutput<'a, S: Tables> {
    /// Store that prepared the schema.
    pub(crate) store: &'a mut S,
    /// Canonical schema borrowed from the worker's cache.
    pub(crate) shape: &'a S::Prepared,
}

/// Open prepared outputs and gather into temporaries during one exclusive worker loan.
pub(crate) trait WriterSessionServicePort<'a, S: Tables + 'a> {
    /// Open the store writer for a bound node's output columns.
    fn writer(self, node: PlanNodeId, room: RowCount) -> Result<S::Writer, OperatorFault>;
    /// Open a physical writer with the deduplicated cached representation of this plan's input or output.
    fn temporary_writer(
        &mut self,
        slot: WriterSlot,
        shape: &Shape,
        room: RowCount,
    ) -> Result<S::Writer, OperatorFault>;
    /// Supply a correctly shaped empty input and reclaim it after the consuming kernel returns.
    fn empty_source(&mut self, node: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault>;
    /// Resolve the output slot for a source or node writer, preparing each canonical shape only once.
    fn ensure_output_slot(&mut self, writer: WriterSlot, shape: &Shape) -> PreparedShapeId;
    /// Gather from an open reader of this store in key order, preserving source order within each key.
    fn gather_keys(
        &mut self,
        shape: &Shape,
        read: &S::Reader<'_>,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<S::Table, OperatorFault>;
    /// Gather a filtered input matching `keys` in original source row order, optionally skipping `NULL`.
    fn gather_keys_ordered(
        &mut self,
        shape: &Shape,
        read: &S::Reader<'_>,
        column: ColumnNumber,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<S::Table, OperatorFault>;
    /// Return the selected store alongside the cached shape for a lazy writer.
    /// This consumes the loan so the writer can use both until publication.
    fn prepared_shape(self, node: PlanNodeId) -> Result<PreparedOutput<'a, S>, OperatorFault>;
}
