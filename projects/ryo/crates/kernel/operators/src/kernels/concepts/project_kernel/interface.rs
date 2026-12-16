//! Project an opened table from a prefix scan or an ordinary kernel.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;

/// Project and deduplicate rows from a bound input.
pub trait ProjectKernelServicePort {
    /// Emit the first occurrence of each projection using one store gather in input order.
    ///
    /// # Errors
    /// Returns the projection fault when the selected rows cannot be written.
    fn project_distinct(self, selected: &[ColumnNumber]) -> Result<(), OperatorFault>;
}
