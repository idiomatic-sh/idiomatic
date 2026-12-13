//! Open worker writers and borrow validated language fills.

use super::types::{WorkerFiller, WorkerWriter};
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use crate::tables::concepts::worker_table::interface::FillColumns;
use crate::tables::concepts::worker_table::types::{FilledInner, WorkerTable};
use ryo_table::{Count, RowCount, TableError};

/// Allocate writers and validate submitted language columns.
pub(crate) trait Writers<C: FillColumns> {
    /// Successful validation retains the originating worker.
    type Slot: FilledSlot<C>;
    /// Acquire buffers for the whole shape.
    #[must_use = "discarding a writer releases its acquired columns"]
    fn open_pooled(&self, prepared: &PreparedShape, room: RowCount) -> WorkerWriter<C>;
    /// Acquire only the source columns.
    #[must_use = "discarding a writer releases its acquired columns"]
    fn open_prefix(
        &self,
        prepared: &PreparedShape,
        prefix_width: Count,
        source_rows: RowCount,
    ) -> WorkerWriter<C>;
    /// Charge retained capacity to the worker.
    #[must_use = "discarding a writer releases its acquired columns"]
    fn open_retained(&self, prepared: &PreparedShape, room: RowCount) -> WorkerWriter<C>;
    /// Acquire buffers for a language provider.
    #[must_use = "discarding a writer releases its acquired columns"]
    fn open_filler(&self, prepared: &PreparedShape) -> WorkerFiller<C>;
    /// Validate column counts and lengths, returning unused buffers.
    fn validate_fill(&self, fill: WorkerFiller<C>) -> Result<Self::Slot, TableError>;
}

/// A fill stays bound to its originating worker even when inspected through another store.
pub(crate) trait FilledSlot<C: FillColumns> {
    /// Untranslated columns and mapping state.
    fn inner(&self) -> &FilledInner;
    /// Share the validated columns with a table.
    #[must_use = "discarding the table drops its filled table view"]
    fn bound(&self) -> WorkerTable<C>;
}
