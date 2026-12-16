//! Data contracts for graph partitions borrowing key cells from edge rows.
use crate::kernels::concepts::columns::schema::BoundCursors;
use crate::kernels::concepts::graph_read_binding::types::GraphKeys;
use hashbrown::HashTable;
use rustc_hash::FxHasher;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::{CellKind, RowNumber};
use std::hash::Hasher as _;

impl<C> AsRef<[C]> for GraphKeys<C> {
    fn as_ref(&self) -> &[C] {
        self.0.as_ref()
    }
}

impl<C> From<Vec<C>> for GraphKeys<C> {
    fn from(keys: Vec<C>) -> Self {
        Self(BoundCursors::Wide(keys))
    }
}

/// Full hash of the original row's partition columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PartitionHash(pub u64);

/// Full hashes let the table grow without fetching already-indexed rows again.
#[derive(Debug)]
pub(crate) struct PartitionGroup {
    /// Hash of all partition columns of the original row.
    pub hash: PartitionHash,
    /// First source row having these values.
    pub first: RowNumber,
}

/// Reused when a worker builds the next graph, including a differently shaped one.
#[derive(Debug, Default)]
pub(crate) struct Partitions {
    /// Distinct partitions, indexed by full hash and compared against source rows.
    pub groups: HashTable<PartitionGroup>,
}

/// Source columns opened together when a graph index is constructed.
#[derive(Debug)]
pub struct GraphColumns<C, State = ()> {
    /// State owned by this index build and consumed by its worker's walks.
    pub state: State,
    /// Physical destination cursor shared by all walks.
    pub destination: C,
    /// Physical keys in declared partition order.
    pub keys: GraphKeys<C>,
    /// Source and destination kinds in output order.
    pub endpoints: [CellKind; 2],
}

/// Incremental partition hash shared with the DFS index, which appends a vertex.
#[derive(Clone)]
pub(crate) struct PartitionPrefix(pub FxHasher);

impl FromIterator<CellWord> for PartitionPrefix {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = CellWord>,
    {
        let mut hash = FxHasher::default();
        for word in iter {
            hash.write_u64(u64::from(word));
        }
        Self(hash)
    }
}

impl FromIterator<CellWord> for PartitionHash {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = CellWord>,
    {
        Self(PartitionPrefix::from_iter(iter).0.finish())
    }
}

/// A tuple in a physical source row, with access to its partition index.
pub(crate) struct PartitionRow<'a, C>(pub &'a mut Partitions, pub &'a [C], pub RowNumber);

impl<C: ColumnReadServicePort> From<PartitionRow<'_, C>> for RowNumber {
    /// Enter this row and return the first row with the same key. The empty key maps to row zero.
    fn from(PartitionRow(index, columns, row): PartitionRow<'_, C>) -> Self {
        if columns.is_empty() {
            return 0.into();
        }
        let hash = PartitionHash::from_iter(columns.iter().map(|column| column.at(row)));
        let slot = index.groups.entry(
            hash.0,
            |entry| {
                entry.hash == hash
                    && columns
                        .iter()
                        .all(|column| column.at(row) == column.at(entry.first))
            },
            |entry| entry.hash.0,
        );
        slot.or_insert(PartitionGroup { hash, first: row })
            .get()
            .first
    }
}

/// Borrowed lookup using supplied key cells instead of another physical row.
pub(crate) struct PartitionProbe<'a, C>(pub &'a Partitions, pub &'a [C], pub &'a [CellWord]);

impl<C: ColumnReadServicePort> From<PartitionProbe<'_, C>> for Option<RowNumber> {
    fn from(PartitionProbe(index, columns, values): PartitionProbe<'_, C>) -> Self {
        if columns.is_empty() {
            return Some(0.into());
        }
        let hash = PartitionHash::from_iter(values.iter().copied());
        index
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
}
