//! The `numeric_literals` concept's interface.

use crate::domain::model::types::TextBuffer;

/// The `numeric_literals` concept interface.
pub(crate) trait NumericLiterals {
    /// Write the canonical decimal value from Ruff's parsed integer. Ruff retains
    /// the radix-prefixed token as its payload when the integer exceeds u64.
    fn integer_text(&self, integer: &ruff_python_ast::Int, out: &mut TextBuffer) -> Option<()>;
}
