//! Execute the bound span bounds operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Append both endpoints; splitting a stored span does not need the original file.
pub(crate) trait SpanBoundsKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Append both endpoints; splitting a stored span does not need the original file.
    fn span_bounds(
        &mut self,
        arguments: &Self::Arguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
