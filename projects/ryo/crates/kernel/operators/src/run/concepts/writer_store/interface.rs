//! Prepare worker table shapes and open writers for output and temporary rows.
use crate::kernels::concepts::keyed::schema::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::writers::schema::LazyWriter;
use crate::run::types::{PreparedShapeId, WorkerStorage, WriterSlot};
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowCount;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Allocate and finish worker outputs using retained, deduplicated shapes.
pub(crate) trait WriterStoreServicePort: Tables + Sized {
    /// Open the store writer for a bound node's output columns.
    fn writer(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
        room: RowCount,
    ) -> Result<Self::Writer, OperatorFault>;
    /// Open a physical writer with the deduplicated cached representation of this plan's input or output.
    fn temporary_writer(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        slot: WriterSlot,
        shape: &Shape,
        room: RowCount,
    ) -> Result<Self::Writer, OperatorFault>;
    /// Supply a correctly shaped empty input and reclaim it after the consuming kernel returns.
    fn empty_source(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
        shape: &Shape,
    ) -> Result<Self::Table, OperatorFault>;
    /// Resolve the output slot for a source or node writer, preparing each canonical shape only once.
    fn ensure_output_slot(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        writer: WriterSlot,
        shape: &Shape,
    ) -> PreparedShapeId;
    /// Gather a filtered input in key order, preserving source order within each key.
    fn gather_keys(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        shape: &Shape,
        read: &impl TableReadServicePort,
        column: ColumnNumber,
        keys: Self::DistinctKeys,
    ) -> Result<Self::Table, OperatorFault>;
    /// Gather a filtered input matching `keys` in original source row order, optionally skipping `NULL`.
    fn gather_keys_ordered(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        shape: &Shape,
        read: &impl TableReadServicePort,
        column: ColumnNumber,
        keys: Self::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<Self::Table, OperatorFault>;
    /// Construct a [`LazyWriter`] directly from disjoint store and prepared-shape borrows.
    fn lazy_writer_from<'a>(
        &'a mut self,
        shape: &'a Self::Prepared,
        room: RowCount,
    ) -> LazyWriter<'a, Self>;
    /// Open a [`LazyWriter`] for a bound node's prepared output columns.
    fn lazy_writer<'a>(
        &'a mut self,
        state: &'a WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
        room: RowCount,
    ) -> Result<LazyWriter<'a, Self>, OperatorFault>;
    /// Return a partial table to its writer's store when the operation refused it.
    fn finish_output(
        &mut self,
        writer: Self::Writer,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault>;
}
