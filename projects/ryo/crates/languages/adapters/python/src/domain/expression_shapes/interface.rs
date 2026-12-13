//! The `expression_shapes` concept's interface.

use crate::domain::tokens::types::Token;

use crate::domain::node_projection::types::SyntaxFile;

/// The `expression_shapes` concept interface.
pub(crate) trait ExpressionShapes: WriteExpressionShapes {
    /// The row of the expression `id`, whose shape's class is named by `class`; none for a node that is no expression.
    fn shape_row(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: ryo_language::Position,
        class: ryo_language::Position,
    ) -> Option<ryo_language::ExpressionShapeRow>;

    /// Operators are meaningful; separators, redundant parentheses and lexical trivia are not.
    fn significant(&self, token: Token) -> Option<Token>;
}

/// Stream the requested facts in syntax order.
pub(crate) trait WriteExpressionShapes {
    /// Emit the complete result of one file request.
    fn expression_shape_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        classes: &[Option<ryo_language::Position>],
        rows: &mut impl ryo_language::Rows<ryo_language::ExpressionShapeRow>,
    );
}
