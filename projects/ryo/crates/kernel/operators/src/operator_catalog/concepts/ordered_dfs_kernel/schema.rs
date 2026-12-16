//! Borrowed key and output layouts for ordered edges.
use ryo_table::table::types::{CellWord, RowNumber};
/// Cursors used for both ordering and indexing outgoing edges.
pub(super) struct EdgeOrder<'a, C, R> {
    /// Matching partition fields in the roots.
    pub(super) roots: &'a [R],
    /// Partition tuple in declared order.
    pub(super) partitions: &'a [C],
    /// Source vertex within the partition.
    pub(super) source: C,
    /// Signed order within the outgoing range.
    pub(super) rank: C,
}
/// The four non-partition cells appended for each visited DFS edge.
pub(super) struct EdgeVisit<'a, C> {
    /// Keys and root for the current traversal.
    pub(super) roots: &'a [C],
    /// Source position in the root relation.
    pub(super) row: RowNumber,
    /// Source vertex cell of the visited edge.
    pub(super) source: CellWord,
    /// Destination vertex cell of the visited edge.
    pub(super) destination: CellWord,
    /// Edge identity cell.
    pub(super) edge: CellWord,
    /// Zero-based visit sequence number.
    pub(super) sequence: CellWord,
}
