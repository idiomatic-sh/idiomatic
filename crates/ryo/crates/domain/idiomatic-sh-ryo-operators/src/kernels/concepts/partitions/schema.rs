//! A graph partition borrows its key cells from the first matching edge row.
use crate::kernels::concepts::columns::schema::BoundCursors;
use hashbrown::HashTable;
use ryo_table::{CellKind, CellWord, ColumnRead, RowNumber, TableWrite};
use std::hash::Hasher as _;

/// Full hash of the original row's partition columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PartitionHash(u64);

/// Full hashes let the table grow without fetching already-indexed rows again.
#[derive(Debug)]
struct Group {
    /// Hash of all partition columns of the original row.
    hash: PartitionHash,
    /// First source row having these values.
    first: RowNumber,
}

/// Reused when a worker builds the next graph, including a differently shaped one.
#[derive(Debug, Default)]
pub(crate) struct Partitions {
    /// Distinct partitions, indexed by full hash and compared against source rows.
    groups: HashTable<Group>,
}

/// Clear the former file while retaining the reusable bucket allocation.
pub(crate) fn clear_partitions(partitions: &mut Partitions) {
    partitions.groups.clear();
}

/// Resolve collisions by rereading both rows through the declared partition columns.
pub(crate) fn enter_partition(
    partitions: &mut Partitions,
    columns: &[impl ColumnRead],
    row: RowNumber,
) -> RowNumber {
    if columns.is_empty() {
        return 0.into();
    }
    let hash = hash(columns.iter().map(|column| column.at(row)));
    partitions
        .groups
        .entry(
            hash.0,
            |entry| {
                entry.hash == hash
                    && columns
                        .iter()
                        .all(|column| column.at(row) == column.at(entry.first))
            },
            |entry| entry.hash.0,
        )
        .or_insert_with(|| Group { hash, first: row })
        .get()
        .first
}

/// Read an externally supplied seed without manufacturing an owned key for it.
pub(crate) fn lookup_partition(
    partitions: &Partitions,
    columns: &[impl ColumnRead],
    values: &[CellWord],
) -> Option<RowNumber> {
    if columns.is_empty() {
        return Some(0.into());
    }
    let hash = hash(values.iter().copied());
    partitions
        .groups
        .find(hash.0, |entry| {
            entry.hash == hash
                && columns
                    .iter()
                    .zip(values)
                    .all(|(column, value)| column.at(entry.first) == *value)
        })
        .map(|entry| entry.first)
}

/// Hashing a supplied key follows the same sequence as hashing its table row.
fn hash(words: impl Iterator<Item = CellWord>) -> PartitionHash {
    let mut hash = rustc_hash::FxHasher::default();
    for word in words {
        hash.write_u64(u64::from(word));
    }
    PartitionHash(hash.finish())
}

/// Source columns opened together when a graph index is constructed.
pub(crate) struct GraphColumns<C> {
    /// Physical destination cursor shared by all walks.
    pub destination: C,
    /// Physical keys in declared partition order.
    pub keys: BoundCursors<C>,
    /// Source and destination kinds in output order.
    pub endpoints: [CellKind; 2],
}

/// Write one partitioned result directly from its representative input row.
pub(crate) fn emit_partitioned<C>(
    columns: &GraphColumns<C>,
    writer: &mut impl TableWrite,
    kinds: &[CellKind],
    first: RowNumber,
    origin: CellWord,
    destination: CellWord,
) where
    C: ColumnRead,
{
    let keys = columns.keys.as_ref();
    if keys.is_empty() {
        writer.row(&[origin, destination]);
        return;
    }
    let width = keys.len();
    crate::kernels::concepts::columns::schema::append(
        writer,
        (width + columns.endpoints.len()).into(),
        |column| {
            let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            kinds.get(index).copied().unwrap_or(if index == width {
                columns.endpoints[0]
            } else {
                columns.endpoints[1]
            })
        },
        |column| {
            let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            if let Some(cursor) = keys.get(index) {
                cursor.at(first)
            } else if index == width {
                origin
            } else {
                destination
            }
        },
    );
}
