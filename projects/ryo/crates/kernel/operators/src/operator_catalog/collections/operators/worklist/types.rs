//! Scratch storage for a single worker's worklist.
use crate::operator_catalog::concepts::worklist_lattice::schema::Lattice;
use crate::operator_catalog::concepts::worklist_traversal::schema::Traversal;
use ryo_table::table::{
    schema::ColumnNumber,
    types::{CellKind, RowNumber},
};

/// State retained by one worker between graph runs, including its validated transition index.
#[derive(Default, Debug)]
pub(crate) struct WorkQueue {
    /// Reusable order and least upper bounds.
    pub(crate) lattice: Lattice,
    /// Index and frontier reused separately from the lattice.
    pub(crate) walk: WorklistRows,
}

/// Reusable row ordering and work queue for the current run.
#[derive(Default, Debug)]
pub(crate) struct WorklistRows {
    /// Row indices grouped by partition and root.
    pub(crate) roots: Vec<RowNumber>,
    /// Row indices sorted by transition key.
    pub(crate) edges: Vec<RowNumber>,
    /// Partition columns of the root relation.
    pub(crate) root_keys: Vec<ColumnNumber>,
    /// Kinds of the root partitions in written order.
    pub(crate) root_kinds: Vec<CellKind>,
    /// Corresponding partition columns of the edge relation.
    pub(crate) edge_keys: Vec<ColumnNumber>,
    /// Per-root traversal state cleared before each independently seeded walk.
    pub(crate) traversal: Traversal,
}
