//! Row- and batch-oriented output sink shared by eager store writers and lazy empty-skipping writers.

/// Select and append complete rows without allocating a row buffer.
pub(crate) trait ColumnsServicePort {
    /// Keep the first copy of each left row whose membership in the right input
    /// agrees with the requested hit or miss. Read right columns in left schema order.
    fn copy_matching(
        &self,
        left: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        right: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        order: &[ryo_table::table::schema::ColumnNumber],
        expected: ryo_table::table::types::RowHit,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), crate::operator_catalog::errors::OperatorFault>;
}

/// Write rows or gathered/appended batches without taking ownership of column cell vectors.
pub(crate) trait RowWriteServicePort {
    /// Append one row of cells.
    fn row(&mut self, cells: &[ryo_table::table::types::CellWord]);

    /// Gather selected rows and columns from `from`.
    fn gather(
        &mut self,
        from: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        rows: &[ryo_table::table::types::RowNumber],
        columns: &[ryo_table::table::schema::ColumnNumber],
    );

    /// Append every row from `from`.
    fn append(&mut self, from: &impl ryo_table::table_columns::interface::TableColumnsServicePort);
}

impl<W> RowWriteServicePort for W
where
    W: ryo_table::table_write::interface::TableWriteServicePort,
{
    #[inline]
    fn row(&mut self, cells: &[ryo_table::table::types::CellWord]) {
        ryo_table::table_write::interface::TableWriteServicePort::row(self, cells);
    }

    #[inline]
    fn gather(
        &mut self,
        from: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        rows: &[ryo_table::table::types::RowNumber],
        columns: &[ryo_table::table::schema::ColumnNumber],
    ) {
        use ryo_table::column_read::interface::ColumnReadServicePort as _;
        let selected = columns.iter().map(|&column| {
            let cursor = from.column(column);
            rows.iter().copied().map(move |row| cursor.at(row))
        });
        ryo_table::table_write::interface::TableWriteServicePort::gather(
            self,
            selected,
            rows.len().into(),
        );
    }

    #[inline]
    fn append(&mut self, from: &impl ryo_table::table_columns::interface::TableColumnsServicePort) {
        use ryo_table::column_read::interface::ColumnReadServicePort as _;
        let rows = from.rows();
        let columns = (0..usize::from(from.width())).map(|index| {
            let cursor = from.column(u32::try_from(index).unwrap_or(u32::MAX).into());
            (0..=u32::MAX)
                .take(usize::from(rows))
                .map(move |row| cursor.at(row.into()))
        });
        ryo_table::table_write::interface::TableWriteServicePort::append(self, columns, rows);
    }
}
