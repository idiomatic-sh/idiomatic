//! Shared scalar domain classification exchanged across `pattern_plan` and `query_builder`.

use ryo_relations::table::types::Count;

/// Compile-time scalar domain checked before opening any source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarDomain {
    /// Structural compatibility has no ordering or textual representation.
    Expression,
    /// Borrowed source bytes.
    Text,
    /// Integer coordinates and arithmetic.
    Number,
    /// Fixed-arity tuple of scalar values.
    Tuple(Count),
}
