//! Operations for worker writer.
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use crate::tables::concepts::worker_table::types::FilledInner;

use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;

/// Open pooled, retained and provider-owned table writers.
pub trait WorkerWriterServicePort<C: WorkerTableServicePort> {
    /// Incremental table builder bound to this worker.
    type Writer: TableWriteServicePort<Table = C::Table> + TableFillServicePort;
    /// Shared provider data leased through its originating worker.
    type Validated: Clone + AsRef<FilledInner>;
    /// Share this fill as a table owned by its originating worker.
    fn publish_fill(&self, slot: &Self::Validated) -> C::Table;
    /// Provider builder capable of validating submitted columns.
    type Filler: FillWriterServicePort<Validated = Self::Validated>;
    /// Take writable columns from the worker pool.
    fn open_pooled(&self, prepared: &PreparedShape, room: RowCount) -> Self::Writer;
    /// Acquire only the prefix that will be copied, leaving tails to be adopted.
    fn open_prefix(
        &self,
        prepared: &PreparedShape,
        prefix_width: Count,
        source_rows: RowCount,
    ) -> Self::Writer;
    /// Charge exact column capacities against the worker’s share.
    fn open_retained(&self, prepared: &PreparedShape, room: RowCount) -> Self::Writer;
    /// Accept caller-provided columns for validation.
    fn open_filler(&self, prepared: &PreparedShape) -> Self::Filler;
}
