//! Row- and batch-oriented output sink shared by eager store writers and lazy empty-skipping writers.
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, RowHit, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Disjoint column and sink reborrows from the same paired step.
#[derive(Debug)]
pub struct PairIo<
    'a,
    'write,
    L: TableColumnsServicePort,
    R: TableColumnsServicePort,
    W: RowWriteServicePort,
    const N: usize,
> {
    /// Left reader in encounter order.
    pub left: &'a L,
    /// Right reader, which may provide an index.
    pub right: &'a R,
    /// Additional traversal sources in role order.
    pub related: [&'a R; N],
    /// Sink owned by this step.
    pub writer: &'write mut W,
}

/// Inspect the bound columns, match ordered groups or emit distinct membership results.
pub trait ColumnsServicePort<'scan, const N: usize> {
    /// Selected instruments.
    type Kit: Instruments + 'scan;
    /// Selected ordered pairing strategy.
    type Matcher: 'scan;
    /// Outer input.
    type Left: TableColumnsServicePort + 'scan;
    /// Lookup input.
    type Right: TableColumnsServicePort + 'scan;
    /// Sink retained for the operation.
    type Writer: RowWriteServicePort;
    /// Instrument a complete operation including any nested membership pass.
    fn recorder(&self) -> &'scan Self::Kit;
    /// Use the worker's group matcher.
    fn matcher(&self) -> &'scan Self::Matcher;
    /// Lend disjoint access to the inputs and sink as a unit.
    fn active_pair(&mut self) -> PairIo<'scan, '_, Self::Left, Self::Right, Self::Writer, N>;
    /// Keep the first left row with the expected membership in the aligned right columns.
    ///
    /// # Errors
    /// Returns a fault if a column or row cannot be aligned across the two readers.
    fn copy_matching(
        &mut self,
        order: &[ColumnNumber],
        expected: RowHit,
    ) -> Result<(), OperatorFault>;
}

/// Write rows or gathered/appended batches without taking ownership of column cell vectors.
pub trait RowWriteServicePort {
    /// Append one row of cells.
    fn row(&mut self, cells: &[CellWord]);

    /// Gather selected rows and columns from `from`.
    fn gather(
        &mut self,
        from: &impl TableColumnsServicePort,
        rows: &[RowNumber],
        columns: &[ColumnNumber],
    );

    /// Append every row from `from`.
    fn append(&mut self, from: &impl TableColumnsServicePort);
}

impl<W> RowWriteServicePort for W
where
    W: TableWriteServicePort,
{
    #[inline]
    fn row(&mut self, cells: &[CellWord]) {
        TableWriteServicePort::row(self, cells);
    }

    #[inline]
    fn gather(
        &mut self,
        from: &impl TableColumnsServicePort,
        rows: &[RowNumber],
        columns: &[ColumnNumber],
    ) {
        let selected = columns.iter().map(|&column| {
            let cursor = from.column(column);
            rows.iter().copied().map(move |row| cursor.at(row))
        });
        TableWriteServicePort::gather(self, selected, rows.len().into());
    }

    #[inline]
    fn append(&mut self, from: &impl TableColumnsServicePort) {
        let rows = from.rows();
        let columns = (0..usize::from(from.width())).map(|index| {
            let cursor = from.column(u32::try_from(index).unwrap_or(u32::MAX).into());
            (0..=u32::MAX)
                .take(usize::from(rows))
                .map(move |row| cursor.at(row.into()))
        });
        TableWriteServicePort::append(self, columns, rows);
    }
}
