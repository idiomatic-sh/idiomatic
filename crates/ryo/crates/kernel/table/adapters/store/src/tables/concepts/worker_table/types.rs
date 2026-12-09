//! `WorkerTable` handle and its internal computed, filled, and population storage forms.

use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::concepts::kept_indexes::service::IndexService;
use crate::tables::concepts::kept_indexes::types::KeptIndexes;
use crate::tables::concepts::population::service::PopulationService;
use crate::tables::concepts::population::types::Population;
use crate::tables::concepts::prepared_shape::service::return_spare;
use crate::tables::concepts::worker_column::service::ColumnService;
use crate::tables::concepts::worker_column::types::ColumnCache;
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::RoomStamp;
use instrumentation::Instruments;
use ryo_table::{CellWord, RowCount, Shape, WordMap};
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

/// Shared worker-local context owning the pool, instruments, and constructed sub-concept services once.
#[derive(Debug)]
pub(crate) struct WorkerContext<P, I> {
    /// Column pool acquiring and reclaiming worker buffers.
    pub pool: P,
    /// Measuring adapter recording worker store points.
    pub instruments: I,
    /// Worker room service managing shared scratch, schema interning, and piece postings.
    pub rooms: Rc<RoomService<I>>,
    /// Lazy per-column row index service.
    pub indexes: Rc<IndexService<I>>,
    /// Lent-column translation service for filled tables.
    pub columns: ColumnService<I>,
    /// Population assembly, routing, and materialization service.
    pub population: Rc<PopulationService<I>>,
}

/// Stable domain identifier distinguishing worker tables without pointer identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TableId(pub RoomStamp);

/// Shared inner payload for a validated language fill (shared between `ValidatedFill` and `WorkerTable`).
#[derive(Debug)]
pub(crate) struct FilledInner {
    /// Declared shape of the filled table.
    pub shape: Shape,
    /// Number of filled rows.
    pub rows: RowCount,
    /// Untranslated columns submitted by the language provider.
    pub columns: Vec<Vec<CellWord>>,
    /// Once-installed symbol map translating file-local words to run words.
    pub word_map: OnceCell<WordMap>,
    /// Threshold-triggered per-column translation cache.
    pub cache: ColumnCache,
    /// Lazily-built column indexes over run-namespace values.
    pub indexes: KeptIndexes,
    /// Per-shape spare column pool receiving columns when this fill drops.
    pub spare: Rc<RefCell<Vec<Vec<CellWord>>>>,
}

impl Drop for FilledInner {
    fn drop(&mut self) {
        let released = core::mem::take(&mut self.columns);
        if !released.is_empty() {
            return_spare(&self.spare, released);
        }
    }
}

/// Owned columnar storage for computed or retained tables.
#[derive(Debug)]
pub(crate) struct OwnedInner {
    /// Declared shape of the computed or retained table.
    pub shape: Shape,
    /// Number of stored rows.
    pub rows: RowCount,
    /// Owned columnar cell storage.
    pub columns: Vec<Vec<CellWord>>,
    /// Lazily-built column indexes.
    pub indexes: KeptIndexes,
}

/// Storage backing one `WorkerTable`.
#[derive(Debug)]
pub(crate) enum TableStorage {
    /// Computed or retained columnar table whose columns return to `ColumnPool::give` on final drop.
    Owned(OwnedInner),
    /// Validated language fill whose columns return to `PreparedShape`'s spare on final drop.
    Filled(Rc<FilledInner>),
    /// Multi-piece packed population read in place.
    Population(Population),
}

/// Shared inner handle behind `WorkerTable`.
#[derive(Debug)]
pub(crate) struct WorkerTableInner<P: ColumnPool, I> {
    /// Stable domain identifier for fast same-table equality checks.
    pub id: TableId,
    /// Storage representation backing this table.
    pub storage: TableStorage,
    /// Shared worker context holding pool, room, index, column, and population services.
    pub context: Rc<WorkerContext<P, I>>,
}

/// Internal storage slot for `WorkerTable`.
#[derive(Debug)]
pub(super) struct WorkerTableStorage<P: ColumnPool, I> {
    /// Shared inner table state (`None` only during `Drop`).
    pub inner: Option<Rc<WorkerTableInner<P, I>>>,
}

/// A table on its worker (`!Send`). Cloning shares storage without copying cells; dropping
/// the last handle gives columns back through `P::give` (or to its `PreparedShape` spare).
///
/// Internal table layout is private and cannot be reached by callers:
///
/// ```compile_fail,E0609
/// use instrumentation::Off;
/// use ryo_store::{ColumnPoolService, Stores, WorkerTable};
///
/// fn expose(table: &WorkerTable<ColumnPoolService<Off>, Off>) {
///     let _ = &table.inner;
/// }
/// ```
#[derive(Debug)]
pub struct WorkerTable<P: ColumnPool, I>(WorkerTableStorage<P, I>);

impl<P: ColumnPool, I> From<WorkerTableStorage<P, I>> for WorkerTable<P, I> {
    fn from(storage: WorkerTableStorage<P, I>) -> Self {
        Self(storage)
    }
}

impl<P: ColumnPool, I> AsRef<WorkerTableStorage<P, I>> for WorkerTable<P, I> {
    fn as_ref(&self) -> &WorkerTableStorage<P, I> {
        &self.0
    }
}

impl<P: ColumnPool, I: Instruments> Clone for WorkerTable<P, I> {
    fn clone(&self) -> WorkerTable<P, I> {
        Self(WorkerTableStorage {
            inner: self.0.inner.as_ref().map(Rc::clone),
        })
    }
}

impl<P: ColumnPool, I> Drop for WorkerTable<P, I> {
    fn drop(&mut self) {
        let Some(rc) = self.0.inner.take() else {
            return;
        };
        if let Ok(inner) = Rc::try_unwrap(rc) {
            let WorkerTableInner {
                storage, context, ..
            } = inner;
            if let TableStorage::Owned(mut owned) = storage {
                let columns = core::mem::take(&mut owned.columns);
                if !columns.is_empty() || columns.capacity() > 0 {
                    context.pool.give(PoolColumns::from_vec(columns));
                }
            }
        }
    }
}
