//! Worker-local shared room (`WorkerRoom`) and per-store packed piece blocks (`PieceBlock`).

use crate::tables::concepts::packed_table::types::{HomeFile, SchemaHash, SchemaInterner};
use crate::tables::concepts::packed_words::types::Words;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::{CellWord, Count, IndexSpare, RowCount, RowNumber, Shape};
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// Domain key bucketing cached `PieceBlock` handles by schema content hash, home file, and row count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PieceKey {
    /// Content hash of the packed block's schema.
    pub schema_hash: SchemaHash,
    /// Home file ordinal of the packed block.
    pub home: HomeFile,
    /// Number of rows stored in the packed block.
    pub rows: RowCount,
}

/// Cached `PieceBlock` entries sharing one `PieceKey`, keeping the common single-block case inline.
#[derive(Debug)]
pub(crate) enum PieceBucket {
    /// Single cached piece block for this key (zero inner `Vec` allocation).
    One(Rc<PieceBlock>),
    /// Multiple distinct packed blocks sharing the same `(schema_hash, home, rows)`.
    Many(Vec<Rc<PieceBlock>>),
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
    /// Canonical interned shape of this packed piece.
    pub shape: Shape,
    /// Number of rows in this piece.
    pub rows: RowCount,
    /// Home file ordinal for piece pruning.
    pub home: HomeFile,
    /// Shared compact per-column word storage.
    pub columns: Arc<[Arc<Words>]>,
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
#[derive(Debug, Default)]
pub(crate) struct WorkerRoom {
    /// Reusable index-building buffers (`IX_SCRATCH` / `IX_KEPT` in build 139).
    pub index_spare: RefCell<IndexSpare>,
    /// Per-store `PieceBlock` instances keyed by `(SchemaHash, HomeFile, RowCount)` and matched by `Arc::ptr_eq`.
    pub piece_blocks: RefCell<FxHashMap<PieceKey, PieceBucket>>,
    /// Cached canonical empty `PackedTable` blocks keyed by content-hashed `Shape`.
    pub empty_packs: RefCell<FxHashMap<SchemaHash, Vec<EmptyPackEntry>>>,
    /// Content-hashed schema interner for transfer and receipt.
    pub schemas: RefCell<SchemaInterner>,
    /// Reusable scratch for `Tables::distinct`.
    pub distinct: RefCell<DistinctScratch>,
    /// Reusable sorted key scratch vectors returned when the last `DistinctKeys` clone drops.
    pub key_scratch: RefCell<Vec<Vec<CellWord>>>,
}

/// One cached empty `PackedTable` sharing its immutable schema and empty column slice.
#[derive(Debug)]
pub(crate) struct EmptyPackEntry {
    /// Interned canonical shape of the empty packed block.
    pub shape: Shape,
    /// Shared all-null constant column slice.
    pub columns: Arc<[Arc<Words>]>,
}
