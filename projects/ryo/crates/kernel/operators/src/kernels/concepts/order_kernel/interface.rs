//! Execute the bound order operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Compute per-partition rank and change in positional order, then emit rows in source order.
pub(crate) trait OrderKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Compute per-partition rank and change in positional order, then emit rows in source order.
    fn order(&mut self, arguments: &Self::Arguments, shape: &Shape) -> Result<(), OperatorFault>;
}
