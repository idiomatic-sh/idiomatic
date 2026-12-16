//! Resolve declared names and projected columns in a single source schema.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ColumnName, NameText, ShapeColumn};

/// Column resolution preserves the first duplicate and the source of a missing name.
pub(crate) trait ColumnResolutionServicePort {
    /// Return the first column with this name.
    fn named(&self, name: &ColumnName) -> Result<&ShapeColumn, OperatorFault>;
    /// Copy only the requested fields in projection order.
    fn pick(&self, names: &[ColumnName]) -> Result<Vec<ShapeColumn>, OperatorFault>;
    /// Keep the original fields before the computed fields.
    fn with_columns(&self, extra: impl IntoIterator<Item = ShapeColumn>) -> Shape;
    /// Resolve a declared column number.
    fn ordinal(&self, name: &ColumnName) -> Result<ColumnNumber, OperatorFault>;
    /// Resolve a borrowed spelling without allocating on a hit.
    fn borrowed_ordinal(&self, name: NameText<'_>) -> Result<ColumnNumber, OperatorFault>;
    /// Resolve all requested column numbers in order.
    fn ordinals(&self, names: &[ColumnName]) -> Result<Vec<ColumnNumber>, OperatorFault>;
}
