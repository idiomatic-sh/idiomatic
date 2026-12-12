//! Internal helper types for predicate canonicalization.

use ryo_operators::{ExpressionColumn, LiteralText};
use ryo_table::{Count, Shape};

/// Policy governing how [`ryo_operators::SourceAlias::Unwritten`] column references are handled
/// during single-source `Select` canonicalization.
#[derive(Clone, Copy)]
pub(crate) enum UnwrittenMode<'a> {
    /// Normalize `Unwritten` names present in `Shape` to `$0`, keeping missing names `Unwritten`.
    CheckedShape(&'a Shape),
    /// Fail closed: keep every `Unwritten` name unchanged when no source shape is available.
    PreserveAll,
    /// Normalize all `Unwritten` names to `$0` strictly for merge-key alpha-equivalence.
    NormalizeForKey,
}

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
