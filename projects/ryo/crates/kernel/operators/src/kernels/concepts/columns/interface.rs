//! Ordered join projection planning.
use super::schema::{OpenedColumns, ProjectedColumn};
use crate::operands::types::OutputColumn;
use crate::operator_catalog::collections::operators::ordered_match::types::Input;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort as Paired;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// Share the physical input cursors between projection and pairing.
pub(crate) trait ColumnsServicePort<'scan>: Paired<'scan, 0> {
    /// Resolve every output column before admitting any pair.
    fn bind_projection(
        &mut self,
        left: &Input<'_>,
        right: &Input<'_>,
        output: &[OutputColumn],
        left_opened: &mut OpenedColumns<<Self::Left as TableColumns>::Cursor<'scan>>,
        right_opened: &mut OpenedColumns<<Self::Left as TableColumns>::Cursor<'scan>>,
    ) -> Result<Vec<ProjectedColumn<<Self::Left as TableColumns>::Cursor<'scan>>>, OperatorFault>;
}
