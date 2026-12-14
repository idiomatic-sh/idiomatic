//! The `expression_shapes` concept's interface.

use crate::domain::node::types::SyntaxFile;

/// Stream the requested facts in syntax order.
pub(crate) trait ExpressionShapesServicePort {
    /// The row of the expression `id`, whose shape's class is named by `class`; none for a node that is no expression.
    fn shape_row(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        member: super::types::ShapeMember,
    ) -> Option<ryo_language::ExpressionShapeRow>;

    /// Resolve the key and emit its projection using one coordinate system.
    fn keyed_shape(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        key: ryo_language::CellWord,
        classes: &[Option<ryo_language::Position>],
    ) -> Option<ryo_language::ExpressionShapeRow>;

    /// Emit the complete result of one file request.
    fn expression_shape_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        classes: &[Option<ryo_language::Position>],
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionShapeRow>,
    );
}
