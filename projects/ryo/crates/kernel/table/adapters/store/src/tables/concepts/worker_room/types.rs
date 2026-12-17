//! Worker-local shared room (`WorkerRoom`) and per-store packed piece blocks (`PieceBlock`).

use crate::tables::concepts::packed_table::types::{
    HomeFile, PackedId, SchemaHash, SchemaInterner,
};
use crate::tables::concepts::packed_words::types::{SequenceNumber, StoredWords};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Weak;
use std::sync::Arc;

/// Stable 128-bit identity for one worker room instance (zero global state).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RoomId(pub u128);

/// Monotonic room-scoped sequence stamp minted by a `WorkerRoom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RoomStamp {
    /// Worker room that minted this stamp.
    pub(crate) room: RoomId,
    /// Monotonic sequence number within `room`.
    pub(crate) seq: SequenceNumber,
}

/// Half-open `[start, end)` range of matching entries inside one piece column posting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PiecePostingBounds {
    /// Inclusive lower bound in the posting order.
    pub(crate) start: Count,
    /// Exclusive upper bound in the posting order.
    pub(crate) end: Count,
}

/// Whether a posting binary search finds the inclusive lower bound or exclusive upper bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoundEdge {
    /// First position with value `>= key`.
    Lower,
    /// First position with value `> key`.
    Upper,
}

/// Posting order cached lazily per column on a worker's `PieceBlock`.
#[derive(Debug)]
pub(crate) enum Posting {
    /// Column values are already non-decreasing in source row order.
    Ordered,
    /// Row ordinals sorted by `(value, row_ordinal)`.
    Sorted(Box<[RowNumber]>),
}

/// A packed table as one worker store reads it, keeping first-probe postings for the store's life.
#[derive(Debug)]
pub struct PieceBlock {
    /// Stable domain identifier of the `PackedTable` backing this piece block.
    pub(crate) packed_id: PackedId,
    /// Canonical interned shape of this packed piece.
    pub(crate) shape: Shape,
    /// Number of rows in this piece.
    pub(crate) rows: RowCount,
    /// Home file ordinal for piece pruning.
    pub(crate) home: HomeFile,
    /// Shared compact per-column word storage with stable `WordsId`s.
    pub(crate) columns: Arc<[Arc<StoredWords>]>,
    /// Lazily built per-column postings (`OnceCell` per column avoids holding any `RefCell` across callbacks).
    pub(crate) postings: OnceCell<Box<[OnceCell<Posting>]>>,
    /// Lazily built identity row ordinals (`0..rows`) for `rows_of` on constant, sequence, or ordered columns.
    pub(crate) identity_rows: OnceCell<Box<[RowNumber]>>,
}

/// Reusable scratch buffers for `WorkerTablesServicePort::distinct`.
#[derive(Debug, Default)]
pub struct DistinctScratch {
    /// Seen words for single-column distinct.
    pub(crate) seen: FxHashSet<CellWord>,
    /// Row sort order for multi-column distinct.
    pub(crate) order: Vec<RowNumber>,
    /// Surviving distinct row ordinals.
    pub(crate) kept: Vec<RowNumber>,
}

/// Shared worker-local state held behind one `Rc` across a `Store` and its tables.
#[derive(Debug, Default)]
pub struct WorkerRoom {
    /// Unique 128-bit identity for this worker room.
    pub(crate) room_id: RoomId,
    /// Monotonic sequence counter minting stable packed, table, and population IDs within this room.
    pub(crate) next_id: Cell<SequenceNumber>,
    /// Weak cache of live `PieceBlock` instances keyed by stable `PackedId` so released populations
    /// drop their piece postings and column references immediately.
    pub(crate) piece_blocks: RefCell<FxHashMap<PackedId, Weak<PieceBlock>>>,
    /// Cached canonical empty `PackedTable` blocks keyed by content-hashed `Shape`.
    pub(crate) empty_packs: RefCell<FxHashMap<SchemaHash, Vec<EmptyPackEntry>>>,
    /// Content-hashed schema interner for transfer and receipt.
    pub(crate) schemas: RefCell<SchemaInterner>,
    /// Reusable scratch for `WorkerTablesServicePort::distinct`.
    pub(crate) distinct: RefCell<DistinctScratch>,
    /// Reusable sorted key scratch vectors returned when the last `DistinctKeys` clone drops.
    pub(crate) key_scratch: RefCell<Vec<Vec<CellWord>>>,
}

/// One cached empty `PackedTable` sharing its immutable schema, stable ID, and empty column slice.
#[derive(Debug)]
pub(crate) struct EmptyPackEntry {
    /// Stable domain identifier shared by repeated empty packs of this shape.
    pub(crate) id: PackedId,
    /// Interned canonical shape of the empty packed block.
    pub(crate) shape: Shape,
    /// Shared all-null constant column slice with stable `WordsId`s.
    pub(crate) columns: Arc<[Arc<StoredWords>]>,
}
