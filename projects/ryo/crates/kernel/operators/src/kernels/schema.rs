//! Graph storage and selection scratch reused during file execution.
use crate::compare::types::AnswerBank;
use crate::kernels::concepts::partitions::schema::Partitions;
use crate::kernels::concepts::storage::schema::{Components, NodeSlot, PartitionedVertex, Vertex};
use crate::run::concepts::row_groups::schema::DistinctRows;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, ColumnName, RowCount, RowNumber};
use std::ops::Range;

/// Source and destination spellings within the same input shape.
#[derive(Clone, Copy, Debug)]
pub struct Endpoints<'a> {
    /// Column holding the starting vertex.
    pub start: &'a ColumnName,
    /// Column holding its successor.
    pub end: &'a ColumnName,
}

/// Output requested by the two public reachability operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destinations {
    /// Every endpoint reachable by one or more edges, in discovery order.
    Reachable,
    /// Only reachable nodes with a self-edge, sorted within each start.
    Fixed,
}

/// Worker-owned graph storage. A rebuild clears all prior memberships and reuses allocated capacity.
#[derive(Debug, Default)]
pub struct GraphScratch {
    /// Edge rows grouped by their source and ordered partition.
    pub(crate) edges: Adjacency,
    /// Physical partition kinds reused when writing a complete graph.
    pub(crate) partition_kinds: Vec<CellKind>,
    /// Reusable membership and DFS stack for one origin.
    pub(crate) walk: Search,
    /// Reachable destination row positions for roots requested from the current index.
    pub(crate) runs: FxHashMap<NodeSlot, Range<RowCount>>,
    /// Consecutive discovery-ordered row positions for the cached runs.
    pub(crate) reached_rows: Vec<RowNumber>,
    /// Scratch arrays for full-table component numbering.
    pub(crate) components: Components,
}

/// Edge membership rebuilt once for a table and direction.
#[derive(Debug, Default)]
pub(crate) struct Adjacency {
    /// Partition column ordinals in written order, retained across invocations.
    pub partition_columns: Vec<ColumnNumber>,
    /// Source row identifying each partition without copying the tuple of cells.
    pub groups: Partitions,
    /// Partition and source for every vertex with at least one outgoing edge.
    pub starts: FxHashMap<PartitionedVertex, NodeSlot>,
    /// Distinct start keys in first-seen insertion order for deterministic traversal.
    pub start_order: Vec<PartitionedVertex>,
    /// Outgoing words in input-row order for each active source slot.
    pub outgoing: Vec<Vec<RowNumber>>,
    /// Partitioned sources with explicit self-edges.
    pub fixed: FxHashSet<PartitionedVertex>,
}

/// Working memory cleared between distinct requested origins.
#[derive(Debug, Default)]
pub(crate) struct Search {
    /// Discovered destinations whose outgoing edges have not yet been visited.
    pub stack: Vec<Vertex>,
    /// Reachable words already visited from the current origin.
    pub visited: FxHashSet<Vertex>,
    /// Vertices inserted in the current walk. This avoids clearing a large retained hash table for small walks.
    pub touched: Vec<Vertex>,
    /// Reachable fixed points sorted before emission for the current source.
    pub found: Vec<Vertex>,
}

/// Borrowed worker scratch passed into `select` and sorted-band evaluation.
pub(crate) struct SelectScratch<'a> {
    /// Deduplication table for single-source distinct projections.
    pub seen: &'a mut DistinctRows,
    /// Lock-free 2-bit answer pages owned by the worker.
    pub answers: &'a mut AnswerBank,
}
