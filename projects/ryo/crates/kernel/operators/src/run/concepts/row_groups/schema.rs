//! Data contracts for grouping and deduplicating input rows in first-encounter order.
use ryo_table::RowNumber;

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
    pub buckets: hashbrown::HashTable<Bucket>,
    /// Retain one input row number and accumulator per distinct key.
    pub entries: Vec<Group<T>>,
}

/// The projected row stays in its input table; only a full hash and original ordinal live here.
#[derive(Debug, Default)]
pub(crate) struct DistinctRows(pub hashbrown::HashTable<FirstRow>);

/// The source position representing one unique key.
#[derive(Debug)]
pub(crate) struct FirstRow {
    /// Hash of the ordered projected cells.
    pub hash: GroupHash,
    /// First input row with this projection.
    pub row: RowNumber,
}
