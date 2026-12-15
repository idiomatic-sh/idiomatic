//! Keep distinct left rows missing from the right input.
use crate::operator_catalog::errors::OperatorFault;

/// Keep distinct left rows missing from the right input.
pub(crate) trait DifferenceKernelServicePort {
    /// Keep distinct left rows missing from the right input.
    fn difference(
        &mut self,
        order: &[ryo_table::table::schema::ColumnNumber],
    ) -> Result<(), OperatorFault>;
}
