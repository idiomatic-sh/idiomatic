//! Borrowed key and output layouts for ordered edges.
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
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

impl<C: ColumnRead> EdgeVisit<'_, C> {
    /// Resolve an output ordinal without copying the root tuple.
    fn cell(&self, column: ColumnNumber) -> CellWord {
        let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        if let Some(cursor) = self.roots.get(index) {
            return cursor.at(self.row);
        }
        match index - self.roots.len() {
            0 => self.source,
            1 => self.destination,
            2 => self.edge,
            _ => self.sequence,
        }
    }

    /// The visit determines the width, even if the kind list is incomplete or has extra fields.
    pub(super) fn projection(
        &self,
        kinds: &[CellKind],
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    > {
        let columns = (0..self.roots.len() + 4)
            .map(|i| ColumnNumber::from(u32::try_from(i).unwrap_or(u32::MAX)));
        ProjectedRow {
            kinds: columns.clone().map(|column| {
                let ordinal = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
                kinds.get(ordinal).copied().unwrap_or(CellKind::Number)
            }),
            values: columns.map(|column| self.cell(column)),
        }
    }
}
