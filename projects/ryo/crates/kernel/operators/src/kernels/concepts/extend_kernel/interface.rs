//! Execute the bound extend operation.
use crate::operator_catalog::errors::OperatorFault;

/// Append authored constants to the existing row columns.
pub(crate) trait ExtendKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Append authored constants to the existing row columns.
    fn extend(&mut self, arguments: &Self::Arguments) -> Result<(), OperatorFault>;
}
