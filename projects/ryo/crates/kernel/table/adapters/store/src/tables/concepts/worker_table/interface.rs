//! Construction, lifetime and lookup contracts for worker tables.
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::kept_indexes::interface::Indexes;
use crate::tables::concepts::population::interface::Populations;
use crate::tables::concepts::population::types::Population;
use crate::tables::concepts::worker_column::interface::LentColumns;
use crate::tables::concepts::worker_room::interface::WorkerRooms;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use instrumentation::Instruments;

use ryo_table::{CellWord, Count, RowCount, Shape};
use std::rc::Rc;

/// Recycle language-provider buffers within the pool budget.
pub trait FillColumns {
    /// Worker-bound pool for column acquisition and release.
    type Pool: ColumnPool;
    /// The allocating pool, shared across all live worker handles.
    fn pool(&self) -> &Self::Pool;
    /// Acquires up to `width` reusable columns from this worker's bounded `ColumnPool` for a fill.
    #[must_use = "discarding taken fill columns drops their retained capacity"]
    fn take_fill_columns(&self, width: Count) -> Vec<Vec<CellWord>>;
    /// Returns released fill columns through this worker's bounded `ColumnPool`, dropping
    /// zero-capacity and giant outlier columns (`capacity > MAX_SPARE_COLUMN_CAP`) directly.
    fn return_fill_columns(&self, columns: Vec<Vec<CellWord>>);
}

/// Bind table storage to its allocating worker.
pub(crate) trait TableHandles: FillColumns {
    /// The table bound to this worker.
    type Table;
    /// Validated language data shared without copying.
    type Filled;
    /// The recorder chosen for the run.
    type Kit: Instruments;
    /// Scratch and piece lookup operations.
    type Rooms: WorkerRooms<Self::Kit, Shared = WorkerRoom>;
    /// Column index cache.
    type Indexes: Indexes;
    /// Lent column translator.
    type Columns: LentColumns;
    /// Population routing and materialization.
    type Population: Populations;
    /// Borrow the recorder attached to table operations.
    fn instruments(&self) -> &Self::Kit;
    /// Borrow shared room operations.
    fn rooms(&self) -> &Self::Rooms;
    /// Borrow index operations.
    fn indexes(&self) -> &Self::Indexes;
    /// Borrow translation operations.
    fn columns(&self) -> &Self::Columns;
    /// Borrow population operations.
    fn population(&self) -> &Self::Population;
    /// Wraps computed columns in a `WorkerTable`.
    #[must_use = "discarding the table handle drops its pooled columns"]
    fn wrap_owned(
        self: &Rc<Self>,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
    ) -> Self::Table;
    /// Wraps computed or retained columns in a `WorkerTable`, carrying `retained_cells` for pool release.
    #[must_use = "discarding the table handle drops its owned columns"]
    fn wrap_owned_with_retained(
        self: &Rc<Self>,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
        retained_cells: Count,
    ) -> Self::Table;
    /// Wraps a shared `FilledInner` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops the filled table view"]
    fn wrap_filled(self: &Rc<Self>, filled: Rc<Self::Filled>) -> Self::Table;
    /// Wraps a `Population` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops the assembled population"]
    fn wrap_population(self: &Rc<Self>, population: Population) -> Self::Table;
}
