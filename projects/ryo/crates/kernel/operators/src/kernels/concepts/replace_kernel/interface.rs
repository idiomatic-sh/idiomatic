//! Execute the bound replace operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Append rewritten text IDs through the current worker dictionary.
pub(crate) trait ReplaceKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Append rewritten text IDs through the current worker dictionary.
    fn replace(
        &mut self,
        arguments: &Self::Arguments,
        pattern: &Result<regex::bytes::Regex, OperatorFault>,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
