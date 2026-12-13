//! The `expression_shapes` concept's interface.

use crate::domain::tokens::types::Token;

use crate::domain::node::types::SyntaxFile;

/// The `expression_shapes` concept interface.
pub(crate) trait ExpressionShapes {
    /// Batch writer bound to the requesting worker.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteExpressionShapes;

    /// Borrow the kit once for a complete file request.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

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
