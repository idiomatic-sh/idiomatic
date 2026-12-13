//! Ordered join projection planning.
use super::schema::ProjectedColumn;
use crate::operator_catalog::collections::operators::ordered_match::types::Input;
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::columns::interface::ColumnCache;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::TableColumns;

/// Share the physical input cursors between projection and pairing.
pub(crate) trait OrderedProjection {
    /// Resolve every output column before admitting any pair.
    fn bind_projection<'a, Rows>(
        &self,
        left: &Input<'a, Rows>,
        right: &Input<'a, Rows>,
        output: &[OutputColumn],
        left_opened: &mut impl ColumnCache<Rows::Cursor<'a>>,
        right_opened: &mut impl ColumnCache<Rows::Cursor<'a>>,
    ) -> Result<Vec<ProjectedColumn<Rows::Cursor<'a>>>, OperatorFault>
    where
        Rows: TableColumns;
}
