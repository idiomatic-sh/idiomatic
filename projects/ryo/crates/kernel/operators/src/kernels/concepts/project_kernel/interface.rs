//! Project an opened table from a prefix scan or an ordinary kernel.
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
/// Project and deduplicate rows from a bound input.
pub(crate) trait ProjectKernelServicePort {
    /// Emit the first occurrence of each projection using one store gather in input order.
    fn project<W>(
        &self,
        source: &impl TableColumns,
        selected: &[ryo_table::table::schema::ColumnNumber],
        writer: &mut W,
        seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
        kept: &mut Vec<ryo_table::table::types::RowNumber>,
    ) -> Result<(), OperatorFault>
    where
        W: RowWriteServicePort;
}
