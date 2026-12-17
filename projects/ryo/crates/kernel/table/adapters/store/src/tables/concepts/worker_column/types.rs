//! `Copy` column cursors (`ColumnReader`) and shared lent-column translation caches.

use crate::tables::concepts::packed_words::types::Words;
use crate::tables::concepts::worker_room::types::PieceBlock;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::WordMap;
use std::cell::OnceCell;
use std::rc::Rc;

/// Count of lent reads against one column used to trigger full-column translation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReadAsks(pub u32);

/// Internal representation of a borrowed column cursor.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum ColumnCursor<'c> {
    /// Computed or already-translated column slice.
    Owned(&'c [CellWord]),
    /// Lent numeric/span/file/flag provider column slice (never copied or translated).
    Numbers(&'c [CellWord]),
    /// Lent node provider column slice (strips high file half while preserving `NULL`).
    Nodes(&'c [CellWord]),
    /// Lent symbol provider column slice (translates through the installed `WordMap`).
    Words(&'c [CellWord], &'c WordMap),
    /// Packed piece column decoded in place within its piece row bound.
    Packed(&'c Words, RowCount),
    /// Multi-piece population column decoded in place via piece offsets without materializing.
    Population {
        /// Ordered non-empty piece blocks backing this population.
        pieces: &'c [Rc<PieceBlock>],
        /// Starting global row offset for each piece (strictly ascending, same length as `pieces`).
        offsets: &'c [RowNumber],
        /// Column ordinal decoded within each piece block.
        column: ColumnNumber,
    },
    /// Empty column with zero rows.
    Empty,
}

/// Stable identifier associating one `ColumnCache` with its read-ask counters on `WorkerColumnService`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct CacheId(pub u64);

/// Per-column threshold-triggered translation cache shared across views of a lent filled table.
#[derive(Debug)]
pub struct ColumnCache {
    /// Service-assigned identifier keying read-ask counters on `WorkerColumnService`.
    pub(crate) id: CacheId,
    /// Per-column lazily translated run-namespace word buffers.
    pub(crate) cells: Vec<OnceCell<Vec<CellWord>>>,
}

/// Node with a file ordinal encoded in its high half.
pub(crate) struct NodeWord(pub CellWord);

/// Whether the provider's symbol identifiers require translation.
#[derive(Debug, Clone, Copy)]
pub enum WordTranslation<'a> {
    /// The original identifiers are already usable.
    Original,
    /// Translate provider identifiers through this dictionary.
    Mapped(&'a WordMap),
}

impl<'a> From<Option<&'a WordMap>> for WordTranslation<'a> {
    fn from(map: Option<&'a WordMap>) -> Self {
        map.map_or(Self::Original, Self::Mapped)
    }
}
