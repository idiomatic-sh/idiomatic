//! `WorkerWriter`, `WorkerFiller` and `ValidatedFill` types.

use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::concepts::prepared_shape::service::return_spare;
use crate::tables::concepts::worker_table::service::TableService;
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

/// Internal storage of a `WorkerWriter`.
#[derive(Debug)]
pub(super) struct WorkerWriterStorage<P: ColumnPool, I> {
    /// Declared shape being written.
    pub shape: Shape,
    /// Acquired or retained column buffers.
    pub columns: Vec<Vec<CellWord>>,
    /// Number of columns pre-acquired in `columns` at open time.
    pub pre_acquired: Count,
    /// Next column slot eligible for `TableFill::take` without extra pool borrowing.
    pub next_take: Count,
    /// Initial row-room hint supplied at open time.
    pub room_hint: RowCount,
    /// Count of columns populated so far.
    pub filled_columns: Count,
    /// Number of rows written so far.
    pub rows: RowCount,
    /// Column pool receiving columns if dropped unfinished.
    pub pool: P,
    /// Measuring adapter for write operations.
    pub instruments: I,
    /// Table factory constructing the finished `WorkerTable`.
    pub tables: TableService<P, I>,
    /// Open vs finished lifecycle state for `Drop`.
    pub state: WriteState,
}

/// A computed or retained table being written; unfinished drops return acquired columns through `P::give`.
#[derive(Debug)]
pub struct WorkerWriter<P: ColumnPool, I>(WorkerWriterStorage<P, I>);

impl<P: ColumnPool, I> From<WorkerWriterStorage<P, I>> for WorkerWriter<P, I> {
    fn from(storage: WorkerWriterStorage<P, I>) -> Self {
        Self(storage)
    }
}

impl<P: ColumnPool, I> AsRef<WorkerWriterStorage<P, I>> for WorkerWriter<P, I> {
    fn as_ref(&self) -> &WorkerWriterStorage<P, I> {
        &self.0
    }
}

impl<P: ColumnPool, I> AsMut<WorkerWriterStorage<P, I>> for WorkerWriter<P, I> {
    fn as_mut(&mut self) -> &mut WorkerWriterStorage<P, I> {
        &mut self.0
    }
}

impl<P: ColumnPool, I> Drop for WorkerWriter<P, I> {
    fn drop(&mut self) {
        if self.0.state == WriteState::Finished {
            return;
        }
        let columns = core::mem::take(&mut self.0.columns);
        if !columns.is_empty() || columns.capacity() > 0 {
            self.0.pool.give(PoolColumns::from_vec(columns));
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

/// Internal storage of a `WorkerFiller`.
#[derive(Debug)]
pub(super) struct WorkerFillerStorage<P, I> {
    /// Declared shape being filled.
    pub shape: Shape,
    /// Owned spare and submitted column buffers with automatic spare return on drop.
    pub buffers: FillerBuffers,
    /// Measuring adapter for fill operations.
    pub instruments: I,
    /// Phantom marker tying the filler to the store's pool type.
    pub _pool: PhantomData<P>,
}

/// A language's fill being written column by column over a `PreparedShape`'s spare.
#[derive(Debug)]
pub struct WorkerFiller<P, I>(WorkerFillerStorage<P, I>);

impl<P, I> From<WorkerFillerStorage<P, I>> for WorkerFiller<P, I> {
    fn from(storage: WorkerFillerStorage<P, I>) -> Self {
        Self(storage)
    }
}

impl<P, I> From<WorkerFiller<P, I>> for WorkerFillerStorage<P, I> {
    fn from(filler: WorkerFiller<P, I>) -> Self {
        filler.0
    }
}

impl<P, I> AsRef<WorkerFillerStorage<P, I>> for WorkerFiller<P, I> {
    fn as_ref(&self) -> &WorkerFillerStorage<P, I> {
        &self.0
    }
}

impl<P, I> AsMut<WorkerFillerStorage<P, I>> for WorkerFiller<P, I> {
    fn as_mut(&mut self) -> &mut WorkerFillerStorage<P, I> {
        &mut self.0
    }
}

/// Internal storage of a `ValidatedFill`.
#[derive(Debug)]
pub(super) struct ValidatedFillStorage<P: ColumnPool, I> {
    /// Shared validated filled table payload.
    pub inner: Rc<FilledInner>,
    /// Table factory constructing bound tables from this fill.
    pub tables: TableService<P, I>,
}

/// Shared validated language fill holding original raw columns and a once-installed `WordMap`.
#[derive(Debug)]
pub struct ValidatedFill<P: ColumnPool, I>(ValidatedFillStorage<P, I>);

impl<P: ColumnPool, I> From<ValidatedFillStorage<P, I>> for ValidatedFill<P, I> {
    fn from(storage: ValidatedFillStorage<P, I>) -> Self {
        Self(storage)
    }
}

impl<P: ColumnPool, I> AsRef<ValidatedFillStorage<P, I>> for ValidatedFill<P, I> {
    fn as_ref(&self) -> &ValidatedFillStorage<P, I> {
        &self.0
    }
}

impl<P: ColumnPool, I: Instruments> Clone for ValidatedFill<P, I> {
    fn clone(&self) -> Self {
        Self(ValidatedFillStorage {
            inner: Rc::clone(&self.0.inner),
            tables: self.0.tables.clone(),
        })
    }
}
