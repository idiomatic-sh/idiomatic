//! Execute the bound group ordinal operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// For each first distinct row, append the number of distinct rows in its group at a lower order.
pub(crate) trait GroupOrdinalKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// For each first distinct row, append the number of distinct rows in its group at a lower order.
    fn group_ordinal(
        &mut self,
        shape: &Shape,
        arguments: &Self::Arguments,
    ) -> Result<(), OperatorFault>;
}
