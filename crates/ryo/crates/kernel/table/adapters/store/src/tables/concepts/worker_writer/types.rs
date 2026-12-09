//! `WorkerWriter`, `WorkerFiller` and `ValidatedFill` types.

use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::concepts::prepared_shape::service::return_spare;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::types::FilledInner;
use instrumentation::Instruments;
use ryo_table::{CellWord, Count, RowCount, Shape};
use std::cell::RefCell;
use std::marker::PhantomData;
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
    shape: Shape,
    /// Acquired or retained column buffers.
    columns: Vec<Vec<CellWord>>,
    /// Number of columns pre-acquired in `columns` at open time.
    pre_acquired: Count,
    /// Next column slot eligible for `TableFill::take` without extra pool borrowing.
    next_take: Count,
    /// Initial row-room hint supplied at open time.
    room_hint: RowCount,
    /// Count of columns populated so far.
    filled_columns: Count,
    /// Number of rows written so far.
    rows: RowCount,
    /// Column pool receiving columns if dropped unfinished.
    pool: P,
    /// Measuring adapter for write operations.
    instruments: I,
    /// Shared worker room handed to the finished table.
    room: Rc<WorkerRoom>,
    /// Open vs finished lifecycle state for `Drop`.
    state: WriteState,
}

impl<P: ColumnPool, I> WorkerWriter<P, I> {
    /// Constructs an open `WorkerWriter` over `columns`.
    #[must_use = "discarding the writer drops its acquired columns"]
    pub(crate) fn from_parts(
        shape: Shape,
        columns: Vec<Vec<CellWord>>,
        room_hint: RowCount,
        pool: P,
        instruments: I,
        room: Rc<WorkerRoom>,
    ) -> Self {
        let pre_acquired = Count::from(columns.len());
        Self {
            shape,
            columns,
            pre_acquired,
            next_take: Count::from(0),
            room_hint,
            filled_columns: Count::from(0),
            rows: RowCount::from(0),
            pool,
            instruments,
            room,
            state: WriteState::Open,
        }
    }

    /// Borrows the writer's shape.
    pub(crate) const fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Borrows the writer's mutable column buffers.
    pub(crate) const fn columns_mut(&mut self) -> &mut Vec<Vec<CellWord>> {
        &mut self.columns
    }

    /// Returns how many columns were pre-acquired at open time.
    pub(crate) const fn pre_acquired(&self) -> Count {
        self.pre_acquired
    }

    /// Returns the next column index eligible for `TableFill::take`.
    pub(crate) const fn next_take(&self) -> Count {
        self.next_take
    }

    /// Updates the next column index eligible for `TableFill::take`.
    pub(crate) const fn set_next_take(&mut self, index: Count) {
        self.next_take = index;
    }

    /// Returns the row-room hint supplied when this writer was opened.
    pub(crate) const fn room_hint(&self) -> RowCount {
        self.room_hint
    }

    /// Returns how many columns have been populated so far.
    pub(crate) const fn filled_columns(&self) -> Count {
        self.filled_columns
    }

    /// Updates how many columns have been populated so far.
    pub(crate) const fn set_filled_columns(&mut self, count: Count) {
        self.filled_columns = count;
    }

    /// Returns how many rows have been written so far.
    pub(crate) const fn rows(&self) -> RowCount {
        self.rows
    }

    /// Updates how many rows have been written so far.
    pub(crate) const fn set_rows(&mut self, rows: RowCount) {
        self.rows = rows;
    }

    /// Borrows the column pool.
    pub(crate) const fn pool(&self) -> &P {
        &self.pool
    }

    /// Borrows the measuring adapter.
    pub(crate) const fn instruments(&self) -> &I {
        &self.instruments
    }

    /// Borrows the worker room.
    pub(crate) const fn room(&self) -> &Rc<WorkerRoom> {
        &self.room
    }

    /// Marks the writer finished so `Drop` will not return its columns to the pool.
    pub(crate) const fn mark_finished(&mut self) {
        self.state = WriteState::Finished;
    }
}

impl<P: ColumnPool, I> Drop for WorkerWriter<P, I> {
    fn drop(&mut self) {
        if self.state == WriteState::Finished {
            return;
        }
        let columns = core::mem::take(&mut self.columns);
        if !columns.is_empty() || columns.capacity() > 0 {
            self.pool.give(PoolColumns::from_vec(columns));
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
struct FillerBuffers {
    /// Per-shape spare column pool.
    spare: Rc<RefCell<Vec<Vec<CellWord>>>>,
    /// Spare columns popped and ready for `TableFill::take` (reversed for O(1) pop).
    available: Vec<Vec<CellWord>>,
    /// Columns submitted via `TableFill::column`.
    submitted: Vec<Vec<CellWord>>,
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
    shape: Shape,
    /// Owned spare and submitted column buffers with automatic spare return on drop.
    buffers: FillerBuffers,
    /// Measuring adapter for fill operations.
    instruments: I,
    /// Phantom marker tying the filler to the store's pool type.
    _pool: PhantomData<P>,
}

impl<P, I> WorkerFiller<P, I> {
    /// Creates a `WorkerFiller` backed by `spare` and its popped `available` columns.
    #[must_use = "discarding the filler drops its reusable fill spare"]
    pub(crate) fn from_parts(
        shape: Shape,
        spare: Rc<RefCell<Vec<Vec<CellWord>>>>,
        available: Vec<Vec<CellWord>>,
        width: Count,
        instruments: I,
    ) -> Self {
        Self {
            shape,
            buffers: FillerBuffers {
                spare,
                available,
                submitted: Vec::with_capacity(usize::from(width)),
            },
            instruments,
            _pool: PhantomData,
        }
    }

    /// Pops one reusable cleared column vector from the fill spare.
    pub(crate) fn pop_available(&mut self) -> Vec<CellWord> {
        let mut buffer = self.buffers.available.pop().unwrap_or_default();
        buffer.clear();
        buffer
    }

    /// Appends a completed column vector to the submitted fill.
    pub(crate) fn push_submitted(&mut self, cells: Vec<CellWord>) {
        self.buffers.submitted.push(cells);
    }

    /// Borrows the measuring adapter.
    pub(crate) const fn instruments(&self) -> &I {
        &self.instruments
    }

    /// Consumes the filler into its shape, spare cell, and submitted columns, returning unused spares.
    pub(crate) fn into_parts(mut self) -> FillerParts {
        let mut unused = core::mem::take(&mut self.buffers.available);
        if !unused.is_empty() {
            unused.reverse();
            return_spare(&self.buffers.spare, unused);
        }
        FillerParts {
            shape: self.shape,
            spare: Rc::clone(&self.buffers.spare),
            submitted: core::mem::take(&mut self.buffers.submitted),
        }
    }
}

/// Shared validated language fill holding original raw columns and a once-installed `WordMap`.
#[derive(Debug)]
pub struct ValidatedFill<P: ColumnPool, I> {
    /// Shared validated filled table payload.
    inner: Rc<FilledInner>,
    /// Column pool cloned into tables bound from this fill.
    pool: P,
    /// Measuring adapter cloned into tables bound from this fill.
    instruments: I,
    /// Shared worker room cloned into tables bound from this fill.
    room: Rc<WorkerRoom>,
}

impl<P: ColumnPool, I> ValidatedFill<P, I> {
    /// Wraps a validated `FilledInner` together with its worker handles.
    #[must_use = "discarding the validated fill drops its filled columns"]
    pub(crate) const fn from_parts(
        inner: Rc<FilledInner>,
        pool: P,
        instruments: I,
        room: Rc<WorkerRoom>,
    ) -> Self {
        Self {
            inner,
            pool,
            instruments,
            room,
        }
    }

    /// Borrows the shared `FilledInner`.
    pub(crate) const fn inner(&self) -> &Rc<FilledInner> {
        &self.inner
    }

    /// Borrows the column pool.
    pub(crate) const fn pool(&self) -> &P {
        &self.pool
    }

    /// Borrows the measuring adapter.
    pub(crate) const fn instruments(&self) -> &I {
        &self.instruments
    }

    /// Borrows the worker room.
    pub(crate) const fn room(&self) -> &Rc<WorkerRoom> {
        &self.room
    }
}

impl<P: ColumnPool, I: Instruments> Clone for ValidatedFill<P, I> {
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
            pool: self.pool.clone(),
            instruments: self.instruments.clone(),
            room: Rc::clone(&self.room),
        }
    }
}
