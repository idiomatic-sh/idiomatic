//! Group input rows by comparing their borrowed columns, in first-encounter order.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{ColumnRead, RowCount, RowNumber};
use std::hash::Hasher as _;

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
struct Bucket {
    /// Hash of the first row, reused when the bucket moves.
    hash: GroupHash,
    /// Position in the encounter-ordered accumulator vector.
    ordinal: GroupIndex,
}

/// Only the ordinal of the first input row identifies an owned group.
#[derive(Debug, Default)]
pub(crate) struct Groups<T> {
    /// Map a hash and first-row comparison to an encounter ordinal.
    buckets: hashbrown::HashTable<Bucket>,
    /// Retain one input row number and accumulator per distinct key.
    entries: Vec<Group<T>>,
}

/// Hash each column exactly once, then compare collisions against the original first rows.
pub(crate) fn position<T>(
    groups: &mut Groups<T>,
    columns: &[impl ColumnRead],
    row: RowNumber,
) -> GroupIndex
where
    T: Default,
{
    position_hashed(groups, columns, row, row_hash(columns, row))
}

/// Find the first row that agrees on every column, even if two unequal rows have the same full hash.
pub(crate) fn position_hashed<T>(
    groups: &mut Groups<T>,
    columns: &[impl ColumnRead],
    row: RowNumber,
    hash: GroupHash,
) -> GroupIndex
where
    T: Default,
{
    let entries = &mut groups.entries;
    let entry = groups.buckets.entry(
        hash.0,
        |bucket| {
            bucket.hash == hash
                && entries.get(bucket.ordinal.0).is_some_and(|record| {
                    columns
                        .iter()
                        .all(|cursor| cursor.at(record.first) == cursor.at(row))
                })
        },
        |bucket| bucket.hash.0,
    );
    entry
        .or_insert_with(|| {
            let ordinal = GroupIndex(entries.len());
            entries.push(Group {
                first: row,
                value: T::default(),
            });
            Bucket { hash, ordinal }
        })
        .get()
        .ordinal
}

/// Access one group by its already-resolved ordinal.
pub(crate) fn data<T>(
    groups: &mut Groups<T>,
    ordinal: GroupIndex,
) -> Result<&mut T, OperatorFault> {
    groups
        .entries
        .get_mut(ordinal.0)
        .map(|record| &mut record.value)
        .ok_or(OperatorFault::NotRun)
}

/// Visit each accumulator once, without probing the keys again.
pub(crate) fn ordered<T>(groups: Groups<T>) -> impl Iterator<Item = Group<T>> {
    groups.entries.into_iter()
}

/// Counts are number cells. The portable aggregate preserves the signed maximum
/// when a caller's machine-sized count exceeds the representable number.
pub(crate) fn count_word(count: RowCount) -> ryo_table::CellWord {
    i64::try_from(usize::from(count))
        .unwrap_or(i64::MAX)
        .cast_unsigned()
        .into()
}

/// The projected row stays in its input table; only a full hash and original ordinal live here.
#[derive(Debug, Default)]
pub(crate) struct DistinctRows(pub hashbrown::HashTable<FirstRow>);
/// The source position representing one unique key.
#[derive(Debug)]
pub(crate) struct FirstRow {
    /// Hash of the ordered projected cells.
    hash: GroupHash,
    /// First input row with this projection.
    row: RowNumber,
}

/// Hash the selected source columns in projection order.
pub(super) fn row_hash(columns: &[impl ColumnRead], row: RowNumber) -> GroupHash {
    let mut hasher = rustc_hash::FxHasher::default();
    for cursor in columns {
        hasher.write_u64(u64::from(cursor.at(row)));
    }
    GroupHash(hasher.finish())
}

/// Keep first occurrences in input order. Even equal full hashes require equality on all columns.
pub(crate) fn first_rows(
    keys: &mut DistinctRows,
    columns: &[impl ColumnRead],
    input: impl Iterator<Item = RowNumber>,
    output: &mut Vec<RowNumber>,
) {
    clear(keys);
    output.clear();
    output.extend(input.filter(|&row| first(keys, columns, row) == Occurrence::First));
}

/// Start a new projection within the worker's retained table capacity.
pub(crate) fn clear(keys: &mut DistinctRows) {
    keys.0.clear();
}

/// Test a projected key from another table against the original retained row for each hash.
pub(crate) fn membership(
    keys: &DistinctRows,
    stored: &[impl ColumnRead],
    probe: &[impl ColumnRead],
    row: RowNumber,
) -> ryo_table::RowHit {
    if stored.len() != probe.len() {
        return ryo_table::RowHit::Miss;
    }
    let hash = row_hash(probe, row);
    if keys
        .0
        .find(hash.0, |first| {
            first.hash == hash
                && stored
                    .iter()
                    .zip(probe)
                    .all(|(left, right)| left.at(first.row) == right.at(row))
        })
        .is_some()
    {
        ryo_table::RowHit::Hit
    } else {
        ryo_table::RowHit::Miss
    }
}

/// Keep only the first input row for each projected tuple, comparing actual cells on a collision.
pub(crate) fn first(
    keys: &mut DistinctRows,
    columns: &[impl ColumnRead],
    row: RowNumber,
) -> Occurrence {
    let hash = row_hash(columns, row);
    if let hashbrown::hash_table::Entry::Vacant(slot) = keys.0.entry(
        hash.0,
        |first| {
            first.hash == hash
                && columns
                    .iter()
                    .all(|column| column.at(row) == column.at(first.row))
        },
        |first| first.hash.0,
    ) {
        let _unique = slot.insert(FirstRow { hash, row });
        Occurrence::First
    } else {
        Occurrence::Repeated
    }
}

/// Publish a group's first key row and its computed number fields in the aggregate's declared order.
pub(crate) fn write_numbers(
    source: &impl ryo_table::StoredRead,
    first: RowNumber,
    keys: &[ryo_table::ColumnNumber],
    cursors: &[impl ColumnRead],
    numbers: &[ryo_table::CellWord],
    writer: &mut impl ryo_table::TableWrite,
) {
    let index =
        |column: ryo_table::ColumnNumber| usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    crate::kernels::concepts::columns::schema::append(
        writer,
        (keys.len() + numbers.len()).into(),
        |field| {
            keys.get(index(field))
                .map_or(ryo_table::CellKind::Number, |&column| source.kind(column))
        },
        |field| {
            let at = index(field);
            match cursors.get(at) {
                Some(column) => column.at(first),
                None => *core::ops::Index::index(numbers, at - keys.len()),
            }
        },
    );
}
