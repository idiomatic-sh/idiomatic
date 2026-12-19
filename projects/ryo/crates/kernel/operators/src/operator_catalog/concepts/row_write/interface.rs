//! The `row_write` contract.

use super::schema::ProjectedRow;
use ryo_table::table::types::{CellKind, CellWord, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort;

/// Accept materialized rows, lazy projections and complete column streams.
pub trait RowWriteServicePort {
    /// Append one materialized row.
    fn row(&mut self, cells: &[CellWord]);
    /// Consume one projected row, including an empty one.
    fn project_row(
        &mut self,
        row: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    );
    /// Gather selected columns. The count preserves multiplicity at zero width.
    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    );
    /// Append columns in storage order.
    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    );
}

impl<W: TableWriteServicePort> RowWriteServicePort for W {
    fn row(&mut self, cells: &[CellWord]) {
        TableWriteServicePort::row(self, cells);
    }
    fn project_row(
        &mut self,
        row: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    ) {
        debug_assert_eq!(
            row.kinds.len(),
            row.values.len(),
            "one kind per projected field"
        );
        TableWriteServicePort::append(self, row.values.map(std::iter::once), 1.into());
    }
    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        TableWriteServicePort::gather(self, columns, rows);
    }
    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        TableWriteServicePort::append(self, columns, rows);
    }
}
