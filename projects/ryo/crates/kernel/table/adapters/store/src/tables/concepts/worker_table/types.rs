//! `WorkerTable` handle and its internal computed, filled, and population storage forms.

use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::concepts::kept_indexes::service::IndexService;
use crate::tables::concepts::kept_indexes::types::KeptIndexes;
use crate::tables::concepts::population::service::PopulationService;
use crate::tables::concepts::population::types::Population;
use crate::tables::concepts::worker_column::service::ColumnService;
use crate::tables::concepts::worker_column::types::ColumnCache;
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::RoomStamp;
use instrumentation::Instruments;
use ryo_table::{CellWord, Count, RowCount, Shape, WordMap};
use std::cell::OnceCell;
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
    /// Retained cell capacity charged to `ColumnPool::take_retained` (`0` for pooled tables).
    pub retained_cells: Count,
}

/// Storage backing one `WorkerTable`.
#[derive(Debug)]
pub(crate) enum TableStorage {
    /// Computed or retained columnar table whose columns return to `ColumnPool::give` on final drop.
    Owned(OwnedInner),
    /// Validated language fill whose columns return to `ColumnPool` on final drop.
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

/// A table on its worker (`!Send`). Cloning shares storage without copying cells; dropping
/// the last handle gives columns back through `P::give` (or to its `PreparedShape` spare).
///
/// Internal table layout is private and cannot be reached by callers:
///
/// ```compile_fail,E0616
/// use instrumentation::Off;
/// use ryo_store::{ColumnPoolService, Stores, WorkerTable};
///
/// fn expose(table: &WorkerTable<ColumnPoolService<Off>, Off>) {
///     let _ = &table.inner;
/// }
/// ```
#[derive(Debug)]
pub struct WorkerTable<P: ColumnPool, I> {
    /// Shared inner table state (`None` only during `Drop`).
    pub(super) inner: Option<Rc<WorkerTableInner<P, I>>>,
}

impl<P: ColumnPool, I: Instruments> Clone for WorkerTable<P, I> {
    fn clone(&self) -> WorkerTable<P, I> {
        Self {
            inner: self.inner.as_ref().map(Rc::clone),
        }
    }
}

impl<P: ColumnPool, I> Drop for WorkerTable<P, I> {
    fn drop(&mut self) {
        let Some(rc) = self.inner.take() else {
            return;
        };
        if let Ok(inner) = Rc::try_unwrap(rc) {
            let WorkerTableInner {
                storage, context, ..
            } = inner;
            match storage {
                TableStorage::Owned(mut owned) => {
                    let columns = core::mem::take(&mut owned.columns);
                    let retained = owned.retained_cells;
                    if usize::from(retained) > 0 {
                        context
                            .pool
                            .give_retained(retained, PoolColumns::from_vec(columns));
                    } else if !columns.is_empty() || columns.capacity() > 0 {
                        context.pool.give(PoolColumns::from_vec(columns));
                    } else {
                        // Empty unretained column vector needs no pool return.
                    }
                }
                TableStorage::Filled(filled_rc) => {
                    if let Ok(mut filled) = Rc::try_unwrap(filled_rc) {
                        let columns = core::mem::take(&mut filled.columns);
                        if !columns.is_empty() {
                            context.return_fill_columns(columns);
                        }
                    }
                }
                TableStorage::Population(_) => {}
            }
        }
    }
}
