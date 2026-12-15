//! Keep distinct left rows found in the right input.
use crate::operator_catalog::errors::OperatorFault;

/// Keep distinct left rows found in the right input.
pub(crate) trait IntersectionKernelServicePort {
    /// Keep distinct left rows found in the right input.
    fn intersection(
        &mut self,
        order: &[ryo_table::table::schema::ColumnNumber],
    ) -> Result<(), OperatorFault>;
}
