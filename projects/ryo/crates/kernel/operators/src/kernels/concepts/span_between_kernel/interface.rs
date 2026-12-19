//! Execute the bound span between operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Append the interval between the two spans in the caller’s written order.
pub(crate) trait SpanBetweenKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Append the interval between the two spans in the caller’s written order.
    fn span_between(
        &mut self,
        arguments: &Self::Arguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
