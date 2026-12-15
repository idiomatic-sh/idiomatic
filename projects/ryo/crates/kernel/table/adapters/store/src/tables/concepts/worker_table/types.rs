//! `WorkerTable` handle and its internal computed, filled, and population storage forms.

use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort as _;
use crate::tables::concepts::kept_indexes::types::KeptIndexes;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::column_pool::types::PoolColumns;

use crate::tables::concepts::population::types::Population;

use crate::tables::concepts::worker_column::types::ColumnCache;

use crate::tables::concepts::worker_room::types::RoomStamp;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::WordMap;
use std::cell::OnceCell;
use std::rc::Rc;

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
    /// Retained cell capacity charged to `ColumnPoolServicePort::take_retained` (`0` for pooled tables).
    pub retained_cells: Count,
}

/// Storage backing one `WorkerTable`.
#[derive(Debug)]
pub(crate) enum TableStorage {
    /// Computed or retained columnar table whose columns return to `ColumnPoolServicePort::give` on final drop.
    Owned(OwnedInner),
    /// Validated language fill whose columns return to `ColumnPoolServicePort` on final drop.
    Filled(Rc<FilledInner>),
    /// Multi-piece packed population read in place.
    Population(Population),
}

/// Shared inner handle behind `WorkerTable`.
#[derive(Debug)]
pub(crate) struct WorkerTableInner<C: WorkerTableServicePort> {
    /// Stable domain identifier for fast same-table equality checks.
    pub id: TableId,
    /// Storage representation backing this table.
    pub storage: TableStorage,
    /// Shared worker context holding pool, room, index, column, and population services.
    pub context: Rc<C>,
}

/// A table on its worker (`!Send`). Cloning shares storage without copying cells; dropping
/// the last handle gives columns back through `P::give` (or to its `PreparedShape` spare).
///
#[derive(Debug)]
pub(crate) struct WorkerTable<C: WorkerTableServicePort> {
    /// Shared inner table state (`None` only during `Drop`).
    pub(super) inner: Option<Rc<WorkerTableInner<C>>>,
}

impl<C: WorkerTableServicePort> Clone for WorkerTable<C> {
    fn clone(&self) -> WorkerTable<C> {
        Self {
            inner: self.inner.as_ref().map(Rc::clone),
        }
    }
}

impl<C: WorkerTableServicePort> Drop for WorkerTable<C> {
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
                    context.indexes().recycle(&mut owned.indexes);
                    let columns = core::mem::take(&mut owned.columns);
                    let retained = owned.retained_cells;
                    if usize::from(retained) > 0 {
                        context.pool().give_retained(retained, PoolColumns(columns));
                    } else if !columns.is_empty() || columns.capacity() > 0 {
                        context.pool().give(PoolColumns(columns));
                    } else {
                        // Empty unretained column vector needs no pool return.
                    }
                }
                TableStorage::Filled(filled_rc) => {
                    if let Ok(mut filled) = Rc::try_unwrap(filled_rc) {
                        context.indexes().recycle(&mut filled.indexes);
                        let columns = core::mem::take(&mut filled.columns);
                        if !columns.is_empty() {
                            context.return_fill_columns(columns);
                        }
                    }
                }
                TableStorage::Population(mut population) => {
                    if let Some(full) = population.materialized.get_mut() {
                        context.indexes().recycle(&mut full.indexes);
                    }
                }
            }
        }
    }
}
