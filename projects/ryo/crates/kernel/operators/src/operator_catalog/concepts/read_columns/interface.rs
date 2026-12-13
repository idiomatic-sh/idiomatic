//! Open a set of cursors for one physical input.
use crate::operator_catalog::concepts::columns::schema::OpenedColumns;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{ColumnNumber, TableColumns};

/// Open a set of cursors for one physical input.
pub(crate) trait ReadColumns: TableColumns + Sized {
    /// Start a private cache bound to this reader.
    fn opened_columns(&self) -> OpenedColumns<'_, Self>;
    /// Open each requested column once; kernels keep the cursors through their complete scan.
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor<'_>>;
    /// Open the complete row in its original column order.
    fn all_columns(&self) -> Result<Vec<Self::Cursor<'_>>, OperatorFault>;
}
