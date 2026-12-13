//! Set operations retaining rows in their original order.
use crate::operator_catalog::errors::OperatorFault;
/// Select the distinct rows meeting a membership condition.
pub(crate) trait SetMembership {
    /// Keep complete rows belonging to the indicated set, once each in left-input order.
    fn members(
        &self,
        left: &impl ryo_table::TableColumns,
        right: &impl ryo_table::TableColumns,
        order: &[ryo_table::ColumnNumber],
        expected: ryo_table::RowHit,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault>;
}
