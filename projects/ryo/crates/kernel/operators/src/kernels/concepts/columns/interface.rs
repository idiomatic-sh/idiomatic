//! Ordered join projection planning.
use super::schema::ProjectedColumn;
use crate::operator_catalog::collections::operators::ordered_match::types::BoundInput;
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::TableColumns;

/// Share the physical input cursors between projection and pairing.
pub(crate) trait OrderedProjection {
    /// Resolve every output column before admitting any pair.
    fn bind_projection<'a, Rows>(
        &self,
        left: &mut BoundInput<'a, Rows>,
        right: &mut BoundInput<'a, Rows>,
        output: &[OutputColumn],
    ) -> Result<Vec<ProjectedColumn<Rows::Cursor<'a>>>, OperatorFault>
    where
        Rows: TableColumns;
}
