//! The `expression_shapes` concept's interface.
use super::types::ShapeMember;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{CellWord, ExpressionShapeRow, Position, Rows};

/// Stream the requested facts in syntax order.
pub(crate) trait ExpressionShapesServicePort {
    /// The row of the expression `id`, whose shape's class is named by `class`; none for a node that is no expression.
    fn shape_row(&self, file: &SyntaxFile<'_>, member: ShapeMember) -> Option<ExpressionShapeRow>;

    /// Resolve the key and emit its projection using one coordinate system.
    fn keyed_shape(
        &self,
        file: &SyntaxFile<'_>,
        key: CellWord,
        classes: &[Option<Position>],
    ) -> Option<ExpressionShapeRow>;

    /// Emit the complete result of one file request.
    fn expression_shape_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        classes: &[Option<Position>],
        rows: &mut impl Rows<ExpressionShapeRow>,
    );
}
