//! Partition-hash and edge-index records used by the reusable traversal.
use crate::kernels::concepts::partitions::schema::Partitions;
use hashbrown::HashTable;
use rustc_hash::FxHashSet;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use std::ops::Range;

/// Hash of the complete partition and source; collisions still require row comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VertexHash(pub u64);

/// Unvisited indices in the worker's ordered edge list.
#[derive(Clone, Debug, Default)]
pub(crate) struct EdgeRange(pub Range<usize>);

/// One contiguous group of edges for a partition and source.
#[derive(Debug)]
pub(crate) struct EdgeRun {
    /// Bucket used to find candidates.
    pub hash: VertexHash,
    /// Range whose first row verifies the full key.
    pub rows: EdgeRange,
}

/// Row ordinals and the active depth-first walk reused across files by this worker.
#[derive(Default, Debug)]
pub(crate) struct Walk {
    /// Edge row ordinals in traversal order.
    pub(crate) ordered: Vec<RowNumber>,
    /// One contiguous block per partition and source; points back to the original edge rows.
    pub(crate) outgoing: HashTable<EdgeRun>,
    /// Partition columns in the root relation.
    pub(crate) root_columns: Vec<ColumnNumber>,
    /// Physical kinds of the complete ordered output.
    pub(crate) output_kinds: Vec<CellKind>,
    /// Partition columns in the edge relation.
    pub(crate) edge_columns: Vec<ColumnNumber>,
    /// Vertices whose outgoing edges have been scheduled.
    pub(crate) visited: FxHashSet<CellWord>,
    /// Partition and root tuples already emitted.
    pub(crate) roots_seen: Partitions,
    /// Unconsumed edge ranges for active DFS frames.
    pub(crate) stack: Vec<EdgeRange>,
}
