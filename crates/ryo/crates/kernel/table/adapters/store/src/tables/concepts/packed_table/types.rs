//! Sendable packed table block (`PackedTable`) and content-hashed schema interning.

use super::super::packed_words::types::Words;
use rustc_hash::FxHashMap;
use ryo_table::{RowCount, Shape};
use std::sync::Arc;

/// Random 128-bit origin tag scoping monotonic sequence numbers without global state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct OriginId(pub u128);

/// Monotonic sequence number within an `OriginId` or `RoomId`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct SequenceNumber(pub u64);

/// Stable domain identifier distinguishing packed table blocks without pointer comparisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PackedId {
    /// Per-room or standalone 128-bit random origin tag.
    pub origin: OriginId,
    /// Monotonic sequence number within `origin`.
    pub seq: SequenceNumber,
}

/// Content hash of a `Shape`'s ordered column names and kinds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct SchemaHash(pub u64);

/// File ordinal identifying the home file of a packed table block (`0` for empty blocks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct HomeFile(pub u32);

/// Internal storage of a sendable packed table block.
#[derive(Debug)]
pub(super) struct PackedTableStorage {
    /// Stable domain identifier for cache lookup and piece equality.
    pub id: PackedId,
    /// Interned canonical shape shared across packed blocks.
    pub shape: Shape,
    /// Number of rows stored in this block.
    pub rows: RowCount,
    /// Home file ordinal (`0` for empty blocks).
    pub home: HomeFile,
    /// Shared compact per-column word storage.
    pub columns: Arc<[Arc<Words>]>,
}

/// A table's sendable form (`Send + Sync`): holds the canonical `Shape`, row count,
/// home file ordinal, and shared compact columns (`Arc<[Arc<Words>]>`).
#[derive(Debug)]
pub struct PackedTable(PackedTableStorage);

impl From<PackedTableStorage> for PackedTable {
    fn from(storage: PackedTableStorage) -> Self {
        Self(storage)
    }
}

impl AsRef<PackedTableStorage> for PackedTable {
    fn as_ref(&self) -> &PackedTableStorage {
        &self.0
    }
}

/// Content-hashed interner so equal `Shape` declarations share one canonical `Shape` allocation.
#[derive(Debug, Default)]
pub(crate) struct SchemaInterner {
    /// Hash buckets mapping content hashes to canonical shapes.
    pub buckets: FxHashMap<SchemaHash, Vec<Shape>>,
    /// Per-interner random origin for minted renumbered `PackedId`s.
    pub origin: OriginId,
    /// Monotonic sequence counter for minted renumbered `PackedId`s.
    pub next_seq: SequenceNumber,
}
