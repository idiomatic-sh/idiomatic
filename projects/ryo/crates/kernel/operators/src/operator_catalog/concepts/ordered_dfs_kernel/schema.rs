//! Borrowed key and output layouts for ordered edges.
use crate::operator_catalog::concepts::row_write::schema::{InternalRow, ProjectedRow};
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use std::ops::Range;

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

/// A visit's logical columns, read independently from either its kinds or its cells.
pub(super) struct VisitFields<T> {
    /// The remaining positions in the projected row.
    positions: Range<usize>,
    /// Borrowed kind metadata or the root and edge values.
    source: T,
}

impl Iterator for VisitFields<&[CellKind]> {
    type Item = CellKind;

    fn next(&mut self) -> Option<Self::Item> {
        let index = self.positions.next()?;
        Some(self.source.get(index).copied().unwrap_or(CellKind::Number))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.positions.size_hint()
    }
}
impl ExactSizeIterator for VisitFields<&[CellKind]> {}

impl<C: ColumnReadServicePort> Iterator for VisitFields<&EdgeVisit<'_, C>> {
    type Item = CellWord;

    fn next(&mut self) -> Option<Self::Item> {
        let index = self.positions.next()?;
        let visit = self.source;
        if let Some(cursor) = visit.roots.get(index) {
            return Some(cursor.at(visit.row));
        }
        Some(match index - visit.roots.len() {
            0 => visit.source,
            1 => visit.destination,
            2 => visit.edge,
            _ => visit.sequence,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.positions.size_hint()
    }
}
impl<C: ColumnReadServicePort> ExactSizeIterator for VisitFields<&EdgeVisit<'_, C>> {}

/// The visit determines the width, even if the kind list is incomplete or has extra fields.
impl<'a, C: ColumnReadServicePort> From<(&'a EdgeVisit<'a, C>, &'a [CellKind])>
    for InternalRow<VisitFields<&'a [CellKind]>, VisitFields<&'a EdgeVisit<'a, C>>>
{
    fn from((visit, kinds): (&'a EdgeVisit<'a, C>, &'a [CellKind])) -> Self {
        let positions = 0..visit.roots.len() + 4;
        Self(ProjectedRow {
            kinds: VisitFields {
                positions: positions.clone(),
                source: kinds,
            },
            values: VisitFields {
                positions,
                source: visit,
            },
        })
    }
}
