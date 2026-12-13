//! Resolve the output schema from ordered source shapes.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;

/// Resolve the output schema from ordered source shapes.
pub(crate) trait ProjectionShape {
    /// Check aliases, references and column types.
    fn projected(&self, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
}
