//! The `expression_shapes` concept's interface.

use crate::domain::tokens::types::Token;

/// The `expression_shapes` concept interface.
pub(crate) trait ExpressionShapes {
    /// Operators are meaningful; separators, redundant parentheses and lexical trivia are not.
    fn significant(&self, token: Token) -> Option<Token>;
}
