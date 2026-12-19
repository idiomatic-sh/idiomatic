//! Execute the bound group count operation.
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Count in first-encounter group order, optionally counting distinct raw values.
pub(crate) trait GroupCountKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Count in first-encounter group order, optionally counting distinct raw values.
    fn group_count(
        &mut self,
        shape: &Shape,
        arguments: &Self::Arguments,
        file_domain: FileDomain,
    ) -> Result<(), OperatorFault>;
}
