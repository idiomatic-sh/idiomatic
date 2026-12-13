//! Open worker writers and borrow validated language fills.

use super::types::{ValidatedFill, WorkerFiller, WorkerWriter};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use crate::tables::concepts::worker_table::types::{FilledInner, WorkerTable};
use ryo_table::{Count, RowCount, TableError};

/// Allocate writers and validate submitted language columns.
pub(crate) trait Writers<P: ColumnPool, I> {
    /// Acquire buffers for the whole shape.
    fn open_pooled(&self, prepared: &PreparedShape, room: RowCount) -> WorkerWriter<P, I>;
    /// Acquire only the source columns.
    fn open_prefix(
        &self,
        prepared: &PreparedShape,
        prefix_width: Count,
        source_rows: RowCount,
    ) -> WorkerWriter<P, I>;
    /// Charge retained capacity to the worker.
    fn open_retained(&self, prepared: &PreparedShape, room: RowCount) -> WorkerWriter<P, I>;
    /// Acquire buffers for a language provider.
    fn open_filler(&self, prepared: &PreparedShape) -> WorkerFiller<P, I>;
    /// Validate column counts and lengths, returning unused buffers.
    fn validate_fill(&self, fill: WorkerFiller<P, I>) -> Result<ValidatedFill<P, I>, TableError>;
}

/// A fill stays bound to its originating worker even when inspected through another store.
pub(crate) trait FilledSlot<P: ColumnPool, I> {
    /// Untranslated columns and mapping state.
    fn inner(&self) -> &FilledInner;
    /// Share the validated columns with a table.
    fn bound(&self) -> WorkerTable<P, I>;
}
