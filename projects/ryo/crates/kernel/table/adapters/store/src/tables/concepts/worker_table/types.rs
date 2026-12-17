//! `WorkerTable` handle and its internal computed, filled, and population storage forms.

use crate::tables::concepts::kept_indexes::types::KeptIndexes;

use crate::tables::concepts::packed_population::types::Population;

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

/// Shared inner payload for a validated language fill (shared between `FillLease` and `WorkerTable`).
#[derive(Debug)]
pub struct FilledInner {
    /// Declared shape of the filled table.
    pub(crate) shape: Shape,
    /// Number of filled rows.
    pub(crate) rows: RowCount,
    /// Untranslated columns submitted by the language provider.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Once-installed symbol map translating file-local words to run words.
    pub(crate) word_map: OnceCell<WordMap>,
    /// Threshold-triggered per-column translation cache.
    pub(crate) cache: ColumnCache,
    /// Lazily-built column indexes over run-namespace values.
    pub(crate) indexes: KeptIndexes,
}

/// Owned columnar storage for computed or retained tables.
#[derive(Debug)]
pub struct OwnedInner {
    /// Declared shape of the computed or retained table.
    pub(crate) shape: Shape,
    /// Number of stored rows.
    pub(crate) rows: RowCount,
    /// Owned columnar cell storage.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Lazily-built column indexes.
    pub(crate) indexes: KeptIndexes,
    /// Retained cell capacity charged to `ColumnPoolServicePort::take_retained` (`0` for pooled tables).
    pub(crate) retained_cells: Count,
}

/// Storage backing one `WorkerTable`.
#[derive(Debug)]
#[non_exhaustive]
pub enum TableStorage {
    /// Computed or retained columnar table whose columns return to `ColumnPoolServicePort::give` on final drop.
    Owned(OwnedInner),
    /// Validated language fill whose columns return to `ColumnPoolServicePort` on final drop.
    Filled(Rc<FilledInner>),
    /// Multi-piece packed population read in place.
    Population(Population),
}

/// Shared inner handle behind `WorkerTable`.
#[derive(Debug)]
pub(crate) struct WorkerTableInner<C> {
    /// Stable domain identifier for fast same-table equality checks.
    pub(crate) id: TableId,
    /// Storage representation backing this table.
    pub(crate) storage: TableStorage,
    /// Shared worker context holding pool, room, index, column, and population services.
    pub(crate) context: Rc<C>,
}

/// Borrowed storage view. Only final release can detach the backing storage.
pub(crate) enum TableView<'a, C> {
    /// Storage lent by a live table lease.
    Attached(&'a WorkerTableInner<C>),
    /// The last owner has taken the storage for release.
    Released,
}
