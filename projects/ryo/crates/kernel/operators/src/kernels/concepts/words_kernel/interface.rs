//! Execute the bound words operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Emit the requested word forms for each text or path in encounter order.
pub(crate) trait WordsKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Emit the requested word forms for each text or path in encounter order.
    fn words(&mut self, arguments: &Self::Arguments, shape: &Shape) -> Result<(), OperatorFault>;
}
