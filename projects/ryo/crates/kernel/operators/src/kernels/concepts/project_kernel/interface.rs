//! Project an opened table from a prefix scan or an ordinary kernel.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::DistinctRows;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowNumber;

/// Project and deduplicate rows from a bound input.
pub(crate) trait ProjectKernelServicePort {
    /// Emit the first occurrence of each projection using one store gather in input order.
    fn project(
        self,
        selected: &[ColumnNumber],
        seen: &mut DistinctRows,
        kept: &mut Vec<RowNumber>,
    ) -> Result<(), OperatorFault>;
}
