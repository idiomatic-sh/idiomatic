//! Look up columns and construct projections on a logical schema.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{ColumnName, ColumnNumber, Shape, ShapeColumn};

/// Look up columns and construct projections on a logical schema.
pub(crate) trait ShapeColumns {
    /// Look up a column by its spelling, preserving the first duplicate and error payload.
    fn named(&self, name: &ColumnName) -> Result<&ShapeColumn, OperatorFault>;
    /// Copy only the names and kinds requested by the projection.
    fn pick(&self, names: &[ColumnName]) -> Result<Vec<ShapeColumn>, OperatorFault>;
    /// Retain input columns in order before adding synthesized columns.
    fn append_fields(&self, extra: impl IntoIterator<Item = ShapeColumn>) -> Shape;
    /// Resolve a named column against its input schema.
    fn ordinal(&self, name: &ColumnName) -> Result<ColumnNumber, OperatorFault>;
    /// Look up a borrowed column spelling, owning it only when returning the missing-name diagnostic.
    fn borrowed_ordinal(
        &self,
        name: ryo_table::NameText<'_>,
    ) -> Result<ColumnNumber, OperatorFault>;
    /// Resolve named columns in the order specified by the call.
    fn ordinals(&self, names: &[ColumnName]) -> Result<Vec<ColumnNumber>, OperatorFault>;
}
