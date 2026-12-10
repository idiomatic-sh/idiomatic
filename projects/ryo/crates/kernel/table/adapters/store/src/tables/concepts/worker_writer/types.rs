//! `WorkerWriter`, `WorkerFiller` and `ValidatedFill` types.

use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::concepts::prepared_shape::service::return_spare;
use crate::tables::concepts::worker_table::types::{FilledInner, WorkerContext};
use instrumentation::Instruments;
use ryo_table::{CellWord, Count, RowCount, Shape};
use std::cell::RefCell;
use std::rc::Rc;

/// Lifecycle state of a `WorkerWriter` so `Drop` returns columns only on unfinished writers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriteState {
    /// Writer still owns its pooled columns and must return them if dropped unfinished.
    Open,
    /// Writer has handed its columns to a finished `WorkerTable`.
    Finished,
}

/// A computed or retained table being written; unfinished drops return acquired columns through `P::give`.
#[derive(Debug)]
pub struct WorkerWriter<P: ColumnPool, I> {
    /// Declared shape being written.
    pub(super) shape: Shape,
    /// Acquired or retained column buffers.
    pub(super) columns: Vec<Vec<CellWord>>,
    /// Number of columns pre-acquired in `columns` at open time.
    pub(super) pre_acquired: Count,
    /// Next column slot eligible for `TableFill::take` without extra pool borrowing.
    pub(super) next_take: Count,
    /// Initial row-room hint supplied at open time.
    pub(super) room_hint: RowCount,
    /// Count of columns populated so far.
    pub(super) filled_columns: Count,
    /// Number of rows written so far.
    pub(super) rows: RowCount,
    /// Shared worker context holding pool, instruments, room, index, and table services.
    pub(super) context: Rc<WorkerContext<P, I>>,
    /// Open vs finished lifecycle state for `Drop`.
    pub(super) state: WriteState,
}

impl<P: ColumnPool, I> Drop for WorkerWriter<P, I> {
    fn drop(&mut self) {
        if self.state == WriteState::Finished {
            return;
        }
        let columns = core::mem::take(&mut self.columns);
        if !columns.is_empty() || columns.capacity() > 0 {
            self.context.pool.give(PoolColumns::from_vec(columns));
        }
    }
}

/// Consumed parts extracted from a `WorkerFiller` during validation.
#[derive(Debug)]
pub(crate) struct FillerParts {
    /// Declared shape of the fill.
    pub shape: Shape,
    /// Per-shape spare column list.
    pub spare: Rc<RefCell<Vec<Vec<CellWord>>>>,
    /// Columns submitted by the language provider.
    pub submitted: Vec<Vec<CellWord>>,
}

/// Internal RAII guard returning unused spare columns to `PreparedShape` when a `WorkerFiller` drops.
#[derive(Debug)]
pub(super) struct FillerBuffers {
    /// Per-shape spare column pool.
    pub spare: Rc<RefCell<Vec<Vec<CellWord>>>>,
    /// Spare columns popped and ready for `TableFill::take` (reversed for O(1) pop).
    pub available: Vec<Vec<CellWord>>,
    /// Columns submitted via `TableFill::column`.
    pub submitted: Vec<Vec<CellWord>>,
}

impl Drop for FillerBuffers {
    fn drop(&mut self) {
        let mut unused = core::mem::take(&mut self.available);
        if !unused.is_empty() {
            unused.reverse();
            return_spare(&self.spare, unused);
        }
        let unsubmitted = core::mem::take(&mut self.submitted);
        if !unsubmitted.is_empty() {
            return_spare(&self.spare, unsubmitted);
        }
    }
}

/// A language's fill being written column by column over a `PreparedShape`'s spare.
#[derive(Debug)]
pub struct WorkerFiller<P, I> {
    /// Declared shape being filled.
    pub(super) shape: Shape,
    /// Owned spare and submitted column buffers with automatic spare return on drop.
    pub(super) buffers: FillerBuffers,
    /// Shared worker context holding the measuring adapter for fill operations.
    pub(super) context: Rc<WorkerContext<P, I>>,
}

/// Shared validated language fill holding original raw columns and a once-installed `WordMap`.
#[derive(Debug)]
pub struct ValidatedFill<P: ColumnPool, I> {
    /// Shared validated filled table payload.
    pub(super) inner: Rc<FilledInner>,
    /// Shared worker context binding tables created from this fill.
    pub(super) context: Rc<WorkerContext<P, I>>,
}

impl<P: ColumnPool, I: Instruments> Clone for ValidatedFill<P, I> {
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
            context: Rc::clone(&self.context),
        }
    }
}
