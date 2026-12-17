//! Sendable packed table block (`PackedTable`) and content-hashed schema interning.

use super::super::packed_words::types::{OriginId, SequenceNumber, StoredWords};
use rustc_hash::FxHashMap;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;
use std::sync::Arc;

/// Stable domain identifier distinguishing packed table blocks without pointer comparisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PackedId {
    /// Per-room or standalone 128-bit random origin tag.
    pub(crate) origin: OriginId,
    /// Monotonic sequence number within `origin`.
    pub(crate) seq: SequenceNumber,
}

/// Content hash of a `Shape`'s ordered column names and kinds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct SchemaHash(pub u64);

/// File ordinal identifying the home file of a packed table block (`0` for empty blocks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct HomeFile(pub u32);

/// A table's sendable form (`Send + Sync`): holds the canonical `Shape`, row count,
/// home file ordinal, and shared compact columns (`Arc<[Arc<StoredWords>]>`).
#[derive(Clone, Debug)]
pub struct PackedTable {
    /// Stable domain identifier for cache lookup and piece equality.
    pub(crate) id: PackedId,
    /// Interned canonical shape shared across packed blocks.
    pub(crate) shape: Shape,
    /// Number of rows stored in this block.
    pub(crate) rows: RowCount,
    /// Home file ordinal (`0` for empty blocks).
    pub(crate) home: HomeFile,
    /// Shared compact per-column word storage with stable `WordsId`s.
    pub(crate) columns: Arc<[Arc<StoredWords>]>,
}

/// Content-hashed interner so equal `Shape` declarations share one canonical `Shape` allocation.
#[derive(Debug, Default)]
pub(crate) struct SchemaInterner {
    /// Hash buckets mapping content hashes to canonical shapes.
    pub(crate) buckets: FxHashMap<SchemaHash, Vec<Shape>>,
    /// Per-interner random origin for minted renumbered `PackedId`s.
    pub(crate) origin: OriginId,
    /// Monotonic sequence counter for minted renumbered `PackedId`s.
    pub(crate) next_seq: SequenceNumber,
}
