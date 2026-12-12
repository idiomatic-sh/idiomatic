//! Worker-local shared room (`WorkerRoom`) and per-store packed piece blocks (`PieceBlock`).

use crate::tables::concepts::packed_table::types::{
    HomeFile, PackedId, SchemaHash, SchemaInterner,
};
use crate::tables::concepts::packed_words::types::{SequenceNumber, StoredWords};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::{CellWord, Count, IndexSpare, RowCount, RowNumber, Shape, WorkerShare};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Weak;
use std::sync::Arc;

/// Stable 128-bit identity for one worker room instance (zero global state).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RoomId(pub u128);

/// Monotonic room-scoped sequence stamp minted by a `WorkerRoom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RoomStamp {
    /// Worker room that minted this stamp.
    pub room: RoomId,
    /// Monotonic sequence number within `room`.
    pub seq: SequenceNumber,
}

/// Half-open `[start, end)` range of matching entries inside one piece column posting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PiecePostingBounds {
    /// Inclusive lower bound in the posting order.
    pub start: Count,
    /// Exclusive upper bound in the posting order.
    pub end: Count,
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
pub(crate) struct PieceBlock {
    /// Stable domain identifier of the `PackedTable` backing this piece block.
    pub packed_id: PackedId,
    /// Canonical interned shape of this packed piece.
    pub shape: Shape,
    /// Number of rows in this piece.
    pub rows: RowCount,
    /// Home file ordinal for piece pruning.
    pub home: HomeFile,
    /// Shared compact per-column word storage with stable `WordsId`s.
    pub columns: Arc<[Arc<StoredWords>]>,
    /// Lazily built per-column postings (`OnceCell` per column avoids holding any `RefCell` across callbacks).
    pub postings: OnceCell<Box<[OnceCell<Posting>]>>,
    /// Lazily built identity row ordinals (`0..rows`) for `rows_of` on constant, sequence, or ordered columns.
    pub identity_rows: OnceCell<Box<[RowNumber]>>,
}

/// Reusable scratch buffers for `Tables::distinct`.
#[derive(Debug, Default)]
pub(crate) struct DistinctScratch {
    /// Seen words for single-column distinct.
    pub seen: FxHashSet<CellWord>,
    /// Row sort order for multi-column distinct.
    pub order: Vec<RowNumber>,
    /// Surviving distinct row ordinals.
    pub kept: Vec<RowNumber>,
}

/// Shared worker-local state held behind one `Rc` across a `Store` and its tables.
#[derive(Debug)]
pub(crate) struct WorkerRoom {
    /// Unique 128-bit identity for this worker room.
    pub room_id: RoomId,
    /// Active worker concurrency share scaling retained scratch caps.
    pub share: WorkerShare,
    /// Monotonic sequence counter minting stable packed, table, and population IDs within this room.
    pub next_id: Cell<SequenceNumber>,
    /// Reusable index-building buffers (`IX_SCRATCH` / `IX_KEPT` in build 139).
    pub index_spare: RefCell<IndexSpare>,
    /// Weak cache of live `PieceBlock` instances keyed by stable `PackedId` so released populations
    /// drop their piece postings and column references immediately.
    pub piece_blocks: RefCell<FxHashMap<PackedId, Weak<PieceBlock>>>,
    /// Cached canonical empty `PackedTable` blocks keyed by content-hashed `Shape`.
    pub empty_packs: RefCell<FxHashMap<SchemaHash, Vec<EmptyPackEntry>>>,
    /// Content-hashed schema interner for transfer and receipt.
    pub schemas: RefCell<SchemaInterner>,
    /// Reusable scratch for `Tables::distinct`.
    pub distinct: RefCell<DistinctScratch>,
    /// Reusable sorted key scratch vectors returned when the last `DistinctKeys` clone drops.
    pub key_scratch: RefCell<Vec<Vec<CellWord>>>,
}

/// One cached empty `PackedTable` sharing its immutable schema, stable ID, and empty column slice.
#[derive(Debug)]
pub(crate) struct EmptyPackEntry {
    /// Stable domain identifier shared by repeated empty packs of this shape.
    pub id: PackedId,
    /// Interned canonical shape of the empty packed block.
    pub shape: Shape,
    /// Shared all-null constant column slice with stable `WordsId`s.
    pub columns: Arc<[Arc<StoredWords>]>,
}
