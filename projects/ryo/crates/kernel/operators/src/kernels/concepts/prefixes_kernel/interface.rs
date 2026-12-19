//! Execute the bound prefixes operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Write each segment prefix in the order it occurs in the spelling.
pub(crate) trait PrefixesKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Write each segment prefix in the order it occurs in the spelling.
    fn prefixes(&mut self, arguments: &Self::Arguments, shape: &Shape)
    -> Result<(), OperatorFault>;
}
