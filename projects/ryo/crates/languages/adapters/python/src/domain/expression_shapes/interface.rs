//! The `expression_shapes` concept's interface.
use super::types::{ExpressionShapeClasses, ExpressionShapeRowMatch, ShapeMember};
use crate::domain::node::types::SyntaxFile;
use ryo_language::CellWord;
use ryo_language::ExpressionShapeRow;
use ryo_language::Instruments;
use ryo_language::RowsServicePort as Rows;

/// Stream the requested facts in syntax order.
pub(crate) trait ExpressionShapesServicePort {
    /// The row of the expression `id`, whose shape's class is named by `class`; not an expression for any other node.
    fn shape_row(&self, file: &SyntaxFile<'_>, member: ShapeMember) -> ExpressionShapeRowMatch;

    /// Resolve the key and emit its projection using one coordinate system.
    fn keyed_shape(
        &self,
        file: &SyntaxFile<'_>,
        key: CellWord,
        classes: ExpressionShapeClasses<'_>,
    ) -> ExpressionShapeRowMatch;

    /// Recorder shared across requests.
    type Recorder: Instruments;
    /// Retain the selected kit on the projection.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind the chosen row destination for one projection.
    type Projection<'a, Out>: From<(&'a Self, &'a mut Out)>
        + ExpressionShapesProjectionServicePort<Out>
    where
        Self: 'a,
        Out: 'a;
}
/// Write directly to the bound destination.
pub(crate) trait ExpressionShapesProjectionServicePort<Out> {
    /// Emit the complete result of one file request.
    fn expression_shape_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        classes: ExpressionShapeClasses<'_>,
    ) where
        Out: Rows<ExpressionShapeRow>;
}
