//! Operations for worker writer.
use super::types::{WorkerFiller, WorkerWriter};
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;

use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;

/// Open pooled, retained and provider-owned table writers.
pub(crate) trait WorkerWriterServicePort<C: WorkerTableServicePort> {
    /// Take writable columns from the worker pool.
    fn open_pooled(&self, prepared: &PreparedShape, room: RowCount) -> WorkerWriter<C>;
    /// Acquire only the prefix that will be copied, leaving tails to be adopted.
    fn open_prefix(
        &self,
        prepared: &PreparedShape,
        prefix_width: Count,
        source_rows: RowCount,
    ) -> WorkerWriter<C>;
    /// Charge exact column capacities against the worker’s share.
    fn open_retained(&self, prepared: &PreparedShape, room: RowCount) -> WorkerWriter<C>;
    /// Accept caller-provided columns for validation.
    fn open_filler(&self, prepared: &PreparedShape) -> WorkerFiller<C>;
}
