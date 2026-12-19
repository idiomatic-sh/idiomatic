//! Execute the bound fits rendered operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Render each row at its source position and forward rows within the configured display width.
pub(crate) trait FitsRenderedKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Render each row at its source position and forward rows within the configured display width.
    fn fits_rendered(
        &mut self,
        arguments: &Self::Arguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
