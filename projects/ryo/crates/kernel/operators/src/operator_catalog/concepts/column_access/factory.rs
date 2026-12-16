//! Bind caller-selected dependencies behind the component contract.
use super::interface::ColumnAccessServicePort;
use super::service::ColumnAccessService;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Use the supplied table directly. The returned cursors continue to borrow the table.
pub(crate) fn new<T>(reader: &T) -> impl ColumnAccessServicePort<Cursor = T::Cursor<'_>>
where
    T: TableColumnsServicePort,
{
    ColumnAccessService::new(reader)
}
