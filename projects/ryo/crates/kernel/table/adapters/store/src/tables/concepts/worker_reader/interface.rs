//! Borrowed worker and provider reads.
use crate::tables::concepts::worker_table::types::FilledInner;
use ryo_table::table::{schema::ColumnNumber, types::CellWord};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;

/// Open views over tables and file pieces.
pub(crate) trait WorkerReaderServicePort<C> {
    /// Table owned by the selected storage context.
    type Table;
    /// Borrowed reader that cannot outlive its table.
    type Reader<'t>: TableReadServicePort + Copy + 't
    where
        C: 't;
    /// Iterator over borrowed views of the selected pieces.
    type Pieces<'t>: Iterator<Item = Self::Reader<'t>> + 't
    where
        C: 't;
    /// Borrow a reader without copying the underlying table.
    fn open<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        C: 't;
    /// Borrowed untranslated columns.
    type Raw<'t>: TableColumnsServicePort + Copy + 't
    where
        C: 't;
    /// Inspect provider values before their word mapping has been installed.
    fn raw<'t>(&self, filled: &'t FilledInner) -> Self::Raw<'t>
    where
        C: 't;
    /// Iterate over candidate pieces for this key.
    fn pieces<'t>(
        &self,
        table: &'t Self::Table,
        column: ColumnNumber,
        key: CellWord,
    ) -> Self::Pieces<'t>
    where
        C: 't;
}
