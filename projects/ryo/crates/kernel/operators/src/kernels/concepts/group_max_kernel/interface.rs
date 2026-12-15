//! Execute the bound group max operation.
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Retain every row tied for the maximum signed order in its group.
pub(crate) trait GroupMaxKernelServicePort {
    /// Grouping keys and signed order column.
    type Arguments;
    /// Retain every row tied for the maximum signed order in its group.
    fn group_max(
        &mut self,
        shape: &Shape,
        arguments: &Self::Arguments,
        file_domain: FileDomain,
    ) -> Result<(), OperatorFault>;
}
