//! `WorkerWriter`, `WorkerFiller` and `ValidatedFill` types.

use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort as _;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use crate::tables::concepts::worker_table::types::FilledInner;
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::column_pool::types::PoolColumns;

use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use std::rc::Rc;

/// Lifecycle state of a `WorkerWriter` so `Drop` returns columns only on unfinished writers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriteState {
    /// Writer still owns its pooled columns and must return them if dropped unfinished.
    Open,
    /// Writer has handed its columns to a finished `WorkerTable`.
    Finished,
}

/// Whether a `WorkerWriter` draws from the reusable column pool or owns retained capacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RetentionMode {
    /// Ordinary pooled writer whose columns recycle directly through `ColumnPoolServicePort::give`.
    Pooled,
    /// Retained writer whose capacity is charged against `ColumnPoolServicePort` retained accounting.
    Retained,
}

/// A computed or retained table being written; unfinished drops return acquired columns through `P::give`.
#[derive(Debug)]
pub(crate) struct WorkerWriter<C: WorkerTableServicePort> {
    /// Declared shape being written.
    pub(super) shape: Shape,
    /// Acquired or retained column buffers.
    pub(super) columns: Vec<Vec<CellWord>>,
    /// Number of columns pre-acquired in `columns` at open time.
    pub(super) pre_acquired: Count,
    /// Next column slot eligible for `TableFillServicePort::take` without extra pool borrowing.
    pub(super) next_take: Count,
    /// Initial row-room hint supplied at open time.
    pub(super) room_hint: RowCount,
    /// Count of columns populated so far.
    pub(super) filled_columns: Count,
    /// Number of rows written so far.
    pub(super) rows: RowCount,
    /// Shared worker context holding pool, instruments, room, index, and table services.
    pub(crate) context: Rc<C>,
    /// Open vs finished lifecycle state for `Drop`.
    pub(super) state: WriteState,
    /// Pooled vs retained lifecycle policy for column installation, finishing, and drop.
    pub(super) retention: RetentionMode,
    /// Retained cell capacity currently charged to `ColumnPoolServicePort` (`0` for pooled writers).
    pub(super) retained_cells: Count,
}

impl<C: WorkerTableServicePort> Drop for WorkerWriter<C> {
    fn drop(&mut self) {
        if self.state == WriteState::Finished {
            return;
        }
        let columns = core::mem::take(&mut self.columns);
        match self.retention {
            RetentionMode::Retained => {
                self.context
                    .pool()
                    .give_retained(self.retained_cells, PoolColumns(columns));
            }
            RetentionMode::Pooled => {
                if !columns.is_empty() || columns.capacity() > 0 {
                    self.context.pool().give(PoolColumns(columns));
                }
            }
        }
    }
}

/// Consumed parts extracted from a `WorkerFiller` during validation.
#[derive(Debug)]
pub(crate) struct FillerParts {
    /// Declared shape of the fill.
    pub shape: Shape,
    /// Columns submitted by the language provider.
    pub submitted: Vec<Vec<CellWord>>,
}

/// A language's fill being written column by column using columns from the worker's bounded `ColumnPoolServicePort`.
#[derive(Debug)]
pub(crate) struct WorkerFiller<C: WorkerTableServicePort> {
    /// Declared shape being filled.
    pub(super) shape: Shape,
    /// Reusable columns popped and ready for `TableFillServicePort::take` (reversed for O(1) pop).
    pub(super) available: Vec<Vec<CellWord>>,
    /// Columns submitted via `TableFillServicePort::column`.
    pub(super) submitted: Vec<Vec<CellWord>>,
    /// Shared worker context holding the bounded pool and measuring adapter.
    pub(crate) context: Rc<C>,
}

impl<C: WorkerTableServicePort> Drop for WorkerFiller<C> {
    fn drop(&mut self) {
        let mut unused = core::mem::take(&mut self.available);
        if !unused.is_empty() {
            unused.reverse();
            self.context.return_fill_columns(unused);
        }
        let unsubmitted = core::mem::take(&mut self.submitted);
        if !unsubmitted.is_empty() {
            self.context.return_fill_columns(unsubmitted);
        }
    }
}

/// Shared validated language fill holding original raw columns and a once-installed `WordMap`.
#[derive(Debug)]
pub(crate) struct ValidatedFill<C: WorkerTableServicePort> {
    /// Shared validated filled table payload.
    pub(crate) inner: Rc<FilledInner>,
    /// Shared worker context binding tables created from this fill.
    pub(crate) context: Rc<C>,
}

impl<C: WorkerTableServicePort> Clone for ValidatedFill<C> {
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
            context: Rc::clone(&self.context),
        }
    }
}

impl<C: WorkerTableServicePort> Drop for ValidatedFill<C> {
    fn drop(&mut self) {
        if let Some(filled) = Rc::get_mut(&mut self.inner) {
            self.context.indexes().recycle(&mut filled.indexes);
            let columns = core::mem::take(&mut filled.columns);
            if !columns.is_empty() {
                self.context.return_fill_columns(columns);
            }
        }
    }
}
