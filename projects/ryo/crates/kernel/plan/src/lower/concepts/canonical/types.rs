//! Internal helper types for predicate canonicalization.

use ryo_operators::{ExpressionColumn, LiteralText};
use ryo_table::Count;

/// Variant rank ordering key for [`ryo_operators::PlanExpression`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ExprRank(pub u8);

/// Extracted equality or membership text disjunct targeting one column.
pub(super) struct ColTextDisjunct<'a> {
    /// Target column expression.
    pub column: &'a ExpressionColumn,
    /// Matched literal texts.
    pub texts: Vec<LiteralText>,
}

/// Accumulated text literals for one column inside a pure disjunction.
pub(super) struct ColTextGroup {
    /// Target column expression.
    pub column: ExpressionColumn,
    /// Accumulated literal texts.
    pub texts: Vec<LiteralText>,
    /// Number of disjuncts targeting this column.
    pub count: Count,
}
