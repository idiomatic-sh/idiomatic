//! Ordered join projection planning.
use super::schema::{OpenedColumns, ProjectedColumn};
use crate::operands::types::OutputColumn;
use crate::operator_catalog::collections::operators::ordered_match::types::Input;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// Share the physical input cursors between projection and pairing.
pub(crate) trait ColumnsServicePort {
    /// Resolve every output column before admitting any pair.
    fn bind_projection<'a, Rows>(
        &self,
        left: &Input<'a, Rows>,
        right: &Input<'a, Rows>,
        output: &[OutputColumn],
        left_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
        right_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
    ) -> Result<Vec<ProjectedColumn<Rows::Cursor<'a>>>, OperatorFault>
    where
        Rows: TableColumns;
}
