//! Row- and batch-oriented output sink shared by eager store writers and lazy empty-skipping writers.

/// Write rows or gathered/appended batches without taking ownership of column cell vectors.
pub(crate) trait RowWrite {
    /// Append one row of cells.
    fn row(&mut self, cells: &[ryo_table::CellWord]);

    /// Gather selected rows and columns from `from`.
    fn gather(
        &mut self,
        from: &impl ryo_table::TableColumns,
        rows: &[ryo_table::RowNumber],
        columns: &[ryo_table::ColumnNumber],
    );

    /// Append every row from `from`.
    fn append(&mut self, from: &impl ryo_table::TableColumns);
}

impl<W> RowWrite for W
where
    W: ryo_table::TableWrite,
{
    #[inline]
    fn row(&mut self, cells: &[ryo_table::CellWord]) {
        ryo_table::TableWrite::row(self, cells);
    }

    #[inline]
    fn gather(
        &mut self,
        from: &impl ryo_table::TableColumns,
        rows: &[ryo_table::RowNumber],
        columns: &[ryo_table::ColumnNumber],
    ) {
        ryo_table::TableWrite::gather(self, from, rows, columns);
    }

    #[inline]
    fn append(&mut self, from: &impl ryo_table::TableColumns) {
        ryo_table::TableWrite::append(self, from);
    }
}
