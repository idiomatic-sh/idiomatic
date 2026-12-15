//! `Copy` column cursors (`ColumnReader`) and shared lent-column translation caches.

use crate::tables::concepts::packed_words::types::Words;
use crate::tables::concepts::worker_room::types::PieceBlock;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::WordMap;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;

/// Count of lent reads against one column used to trigger full-column translation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReadAsks(pub u32);

/// Internal representation of a borrowed column cursor.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ColumnCursor<'c> {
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

/// A `Copy` column cursor matched once per column for repeated row reads.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ColumnReader<'c>(pub(super) ColumnCursor<'c>);

/// Per-column threshold-triggered translation cache shared across views of a lent filled table.
#[derive(Debug)]
pub(crate) struct ColumnCache {
    /// Per-column lazily translated run-namespace word buffers.
    pub cells: Vec<OnceCell<Vec<CellWord>>>,
    /// Per-column lent read counters triggering translation thresholds.
    pub reads: Vec<Cell<ReadAsks>>,
}

/// Node with a file ordinal encoded in its high half.
pub(crate) struct NodeWord(pub CellWord);
