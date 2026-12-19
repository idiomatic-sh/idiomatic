//! Parse a step expression.
use crate::query_syntax::types::Expression;

/// Parse a step expression.
pub trait QuerySyntaxServicePort<Cursor, Fault>: Send + Sync {
    /// The right side of a `let`: a `select` statement or an operation's call.
    ///
    /// # Errors
    /// Reports a syntax error if the cursor does not start a valid expression.
    fn expression(&self, input: &mut Cursor) -> Result<Expression, Fault>;
}
