//! Execute the bound group min operation.
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Retain every row tied for the minimum signed order in its group.
pub(crate) trait GroupMinKernelServicePort {
    /// Select every tied row at the requested end of each group.
    fn extreme(
        &mut self,
        shape: &Shape,
        arguments: &Self::Arguments,
        order_by: crate::operands::types::SortDirection,
        file_domain: FileDomain,
    ) -> Result<(), OperatorFault>;
    /// Grouping keys and signed order column.
    type Arguments;
    /// Retain every row tied for the minimum signed order in its group.
    fn group_min(
        &mut self,
        shape: &Shape,
        arguments: &Self::Arguments,
        file_domain: FileDomain,
    ) -> Result<(), OperatorFault>;
}
