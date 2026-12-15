//! Data contracts for grouping and deduplicating input rows in first-encounter order.
use hashbrown::HashTable;
use ryo_table::table::types::RowNumber;

/// Hash of a projected row under the worker's Fx hash function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroupHash(pub u64);

/// Position of the first occurrence in the encounter-ordered group records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroupIndex(pub usize);

/// The row supplying the key and the state accumulated for that key.
#[derive(Debug)]
pub(crate) struct Group<T> {
    /// First occurrence in the source.
    pub first: RowNumber,
    /// Operation-specific accumulator.
    pub value: T,
}

/// Whether a projected row was admitted as the first occurrence.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Occurrence {
    /// Store the projected key and emit the row.
    First,
    /// The same projected key has already been emitted.
    Repeated,
}

/// The hash is retained so growing the table never rereads a key cell.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bucket {
    /// Hash of the first row, reused when the bucket moves.
    pub hash: GroupHash,
    /// Position in the encounter-ordered accumulator vector.
    pub ordinal: GroupIndex,
}

/// Only the ordinal of the first input row identifies an owned group.
#[derive(Debug, Default)]
pub(crate) struct Groups<T> {
    /// Map a hash and first-row comparison to an encounter ordinal.
    pub buckets: HashTable<Bucket>,
    /// Retain one input row number and accumulator per distinct key.
    pub entries: Vec<Group<T>>,
}

/// One slot in the generation-stamped distinct-row table.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DistinctSlot {
    /// Generation stamp matching `DistinctRows::epoch` when occupied.
    pub epoch: u32,
    /// First input row with this projection.
    pub row: RowNumber,
    /// Hash of the ordered projected cells.
    pub hash: GroupHash,
}

/// The projected row stays in its input table; a generation-stamped open-addressed table
/// resets in O(1) without memsetting retained capacity, shrinking only past high-water cap.
#[derive(Debug)]
pub(crate) struct DistinctRows {
    /// Power-of-two slot array (empty until first insertion).
    pub slots: Vec<DistinctSlot>,
    /// Number of occupied slots in the current epoch.
    pub len: usize,
    /// Active generation stamp (always >= 1 when slots are live).
    pub epoch: u32,
}

impl Default for DistinctRows {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            len: 0,
            epoch: 1,
        }
    }
}
