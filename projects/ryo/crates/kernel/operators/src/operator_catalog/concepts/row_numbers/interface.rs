//! Enumerate the addressable rows of a relation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::RowNumber;

/// Enumerate the addressable rows of a relation.
pub(crate) trait RowNumbers {
    /// Address every readable row, including the maximal 32-bit ordinal.
    fn row_numbers(self) -> Result<impl Iterator<Item = RowNumber>, OperatorFault>;
}
