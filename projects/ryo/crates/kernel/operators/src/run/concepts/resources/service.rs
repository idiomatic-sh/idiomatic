//! Retain and borrow the native path supplied to a capture.

/// Retain the caller's path allocation across capture operations.
///
/// Consumers borrow native bytes from the handle. Its shared allocation stays opaque.
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// let original = Arc::<Path>::from(Path::new("source"));
/// let captured = ryo_operators::run::service::capture_path(original);
/// let _: Arc<Path> = captured.into();
/// ```
///
/// The handle exposes its bytes through the capture service.
///
/// ```compile_fail,E0277
/// use std::{ops::Deref, path::Path, sync::Arc};
/// fn pointer<T: Deref<Target = Arc<Path>>>() {}
/// pointer::<ryo_operators::CapturePath>();
/// ```
///
/// ```compile_fail,E0277
/// use std::{path::Path, sync::Arc};
/// fn shared<T: AsRef<Arc<Path>>>() {}
/// shared::<ryo_operators::CapturePath>();
/// ```
#[must_use = "the returned path owns the storage used by future captures"]
pub fn capture_path(path: ::std::sync::Arc<::std::path::Path>) -> super::types::CapturePath {
    super::types::CapturePath::from(super::types::PathStorage(path))
}
/// Borrow the native encoded path spelling without making a second path buffer.
#[must_use = "the borrowed bytes are the path representation"]
pub fn bytes(path: &super::types::CapturePath) -> ryo_symbols::TextBytes<'_> {
    path.as_ref().0.as_os_str().as_encoded_bytes().into()
}

use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::{
    Bucket, DistinctRows, FirstRow, Group, GroupHash, GroupIndex, Groups, Occurrence,
};
use ryo_table::{ColumnRead, RowCount, RowNumber};
use std::hash::Hasher as _;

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

/// Hash the selected source columns in projection order.
pub(crate) fn row_hash(columns: &[impl ColumnRead], row: RowNumber) -> GroupHash {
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
    crate::operator_catalog::concepts::columns::service::append_row(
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
