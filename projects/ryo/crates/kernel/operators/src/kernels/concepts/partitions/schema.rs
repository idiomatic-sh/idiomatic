//! Data contracts for graph partitions borrowing key cells from edge rows.
use crate::kernels::concepts::columns::schema::BoundCursors;
use hashbrown::HashTable;
use ryo_table::table::types::{CellKind, RowNumber};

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
pub(crate) struct GraphColumns<C> {
    /// Physical destination cursor shared by all walks.
    pub destination: C,
    /// Physical keys in declared partition order.
    pub keys: BoundCursors<C>,
    /// Source and destination kinds in output order.
    pub endpoints: [CellKind; 2],
}
