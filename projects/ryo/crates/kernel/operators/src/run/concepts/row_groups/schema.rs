//! Data contracts for grouping and deduplicating input rows in first-encounter order.
use hashbrown::HashTable;
use ryo_table::table::types::{RowCount, RowNumber};
use std::vec::IntoIter;

/// Hash of a projected row under the worker's Fx hash function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupHash(pub u64);

/// Position of the first occurrence in the encounter-ordered group records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupIndex(pub usize);

/// The row supplying the key and the state accumulated for that key.
#[derive(Debug)]
pub struct Group<T> {
    /// First occurrence in the source.
    pub first: RowNumber,
    /// Operation-specific accumulator.
    pub value: T,
}

/// Whether a projected row was admitted as the first occurrence.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Occurrence {
    /// Store the projected key and emit the row.
    First,
    /// The same projected key has already been emitted.
    Repeated,
}

/// The hash is retained so growing the table never rereads a key cell.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bucket {
    /// Hash of the first row, reused when the bucket moves.
    pub(super) hash: GroupHash,
    /// Position in the encounter-ordered accumulator vector.
    pub(super) ordinal: GroupIndex,
}

/// Only the ordinal of the first input row identifies an owned group.
#[derive(Debug, Default)]
pub struct Groups<T> {
    /// Map a hash and first-row comparison to an encounter ordinal.
    pub(super) buckets: HashTable<Bucket>,
    /// Retain one input row number and accumulator per distinct key.
    pub(super) entries: Vec<Group<T>>,
}

/// One slot in the generation-stamped distinct-row table.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DistinctSlot {
    /// Generation stamp matching `DistinctRows::epoch` when occupied.
    pub(crate) epoch: u32,
    /// First input row with this projection.
    pub(crate) row: RowNumber,
    /// Hash of the ordered projected cells.
    pub(crate) hash: GroupHash,
}

/// The projected row stays in its input table; a generation-stamped open-addressed table
/// resets in O(1) without memsetting retained capacity, shrinking only past high-water cap.
#[derive(Debug)]
pub struct DistinctRows {
    /// Power-of-two slot array (empty until first insertion).
    pub(crate) slots: Vec<DistinctSlot>,
    /// Number of occupied slots in the current epoch.
    pub(crate) len: usize,
    /// Active generation stamp (always >= 1 when slots are live).
    pub(crate) epoch: u32,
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

/// A row count ready for conversion to a signed number cell.
pub(crate) struct AggregateCount(pub RowCount);

impl<T> IntoIterator for Groups<T> {
    type Item = Group<T>;
    type IntoIter = IntoIter<Self::Item>;
    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}
/// Maximum distinct-row slot capacity retained between calls (16384 × 16B = 256 KiB).
const MAX_RETAINED_DISTINCT_SLOTS: usize = 16_384;

impl DistinctRows {
    /// Start a new projection within the worker's retained table capacity without memsetting slots.
    pub fn clear(&mut self) {
        if self.len == 0 {
            return;
        }
        self.len = 0;
        if self.slots.len() > MAX_RETAINED_DISTINCT_SLOTS {
            self.slots = Vec::new();
            self.epoch = 1;
            return;
        }
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            for slot in &mut self.slots {
                slot.epoch = 0;
            }
            self.epoch = 1;
        }
    }
}
