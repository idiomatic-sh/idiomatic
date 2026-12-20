//! Data types for expression and column-mention walks across marking passes.

use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::steps::types::StepNumber;

/// Number of steps marked by one pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkCount(pub usize);

/// Borrowed column name inspected during pass analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnTarget<'a>(pub &'a str);

/// Whether an expression or step mentions the inspected column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mention {
    /// The column is mentioned.
    Found,
    /// The column is not mentioned.
    Absent,
}

/// Alias under which an expression reads a column during pass analysis.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReadAlias {
    /// Unqualified column read.
    Unaliased,
    /// Qualified alias name.
    Named(AliasName),
    /// Constant appearing in an alias slot of a legacy list constant.
    Other(PlanConstant),
}

/// Planned scalar pushdown computed before mutating `Steps`.
pub(super) struct PushdownPatch {
    /// Join step to mark.
    pub step: StepNumber,
    /// Necessary condition pushed down from its sole consumer.
    pub condition: PlanExpression,
}

/// Whether an expression is total (cannot fail with a runtime call or dynamic error).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PushdownTotality {
    /// Total scalar expression.
    Total,
    /// Contains a function call or non-scalar literal that may fail or require dynamic dispatch.
    Fallible,
}

/// Flattened left-to-right conjunct expressions of an `and` tree.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanConjuncts<'e>(pub Vec<&'e PlanExpression>);
