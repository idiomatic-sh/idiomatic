//! Resumable scalar-expression and select-binding state schemas.
use crate::compare::types::{
    BoundComparison, Comparator, Function, LiteralText, Membership, PlanExpression, Scalar,
};
use crate::operator_catalog::collections::operators::select::types::SelectArguments;
use crate::operator_catalog::concepts::arguments::types::SelectItem;
use crate::operator_catalog::concepts::tokens::types::RegexReason;
use crate::operator_catalog::errors::OperatorFault;
use std::sync::Arc;

/// Explicit continuation frame for iterative expression binding.
pub(crate) enum BindFrame<'a> {
    /// Binding the left operand of a binary comparison.
    CompareLeft {
        /// Comparison operator.
        comparator: Comparator,
        /// Right operand awaiting binding.
        right: &'a PlanExpression,
    },
    /// Binding the right operand of a binary comparison.
    CompareRight {
        /// Comparison operator.
        comparator: Comparator,
        /// Already-bound left operand.
        left: Scalar,
    },
    /// Binding the left operand of a logical `and`.
    AndLeft(&'a PlanExpression),
    /// Binding the right operand of a logical `and`.
    AndRight(Scalar),
    /// Binding the left operand of a logical `or`.
    OrLeft(&'a PlanExpression),
    /// Binding the right operand of a logical `or`.
    OrRight(Scalar),
    /// Binding the operand of a logical `not`.
    Not,
    /// Binding the subject of an `in` / `not in` membership test.
    MemberLeft {
        /// Candidate list items awaiting binding.
        items: &'a [PlanExpression],
        /// Membership polarity.
        membership: Membership,
    },
    /// Binding remaining items of an `in` / `not in` membership list.
    MemberItems {
        /// Already-bound subject.
        left: Scalar,
        /// Remaining candidate items.
        remaining: &'a [PlanExpression],
        /// Already-bound candidate items.
        bound: Vec<Scalar>,
        /// Membership polarity.
        membership: Membership,
    },
    /// Binding remaining arguments of a scalar function call.
    CallArgs {
        /// Function identity.
        function: Function,
        /// Remaining arguments.
        remaining: &'a [PlanExpression],
        /// Already-bound arguments.
        bound: Vec<Scalar>,
    },
    /// Binding remaining arguments of a `matches` call whose literal regex failed admission.
    RejectedArgs {
        /// Original rejected regex pattern.
        pattern: LiteralText,
        /// Parser diagnostic.
        reason: Arc<RegexReason>,
        /// Remaining arguments.
        remaining: &'a [PlanExpression],
        /// Already-bound arguments.
        bound: Vec<Scalar>,
    },
    /// Binding the target operand of a compiled predicate test.
    TestTarget(BoundComparison),
    /// Suspended awaiting `Compare::bind_globs` before binding `target`.
    AwaitGlobs {
        /// Target expression to bind once globs compile.
        target: &'a PlanExpression,
    },
    /// Suspended awaiting `Compare::bind` before binding `target` or fallback `arguments`.
    AwaitLiteral {
        /// Predicate function identity.
        function: Function,
        /// Target expression to bind on success.
        target: &'a PlanExpression,
        /// Original call arguments for `RejectedPattern` fallback on invalid regex.
        arguments: &'a [PlanExpression],
    },
}

/// Bound projected columns before `SelectedColumns::All` expansion.
pub(crate) enum BoundColumns {
    /// Expand every distinct column across the input shapes.
    All,
    /// Explicitly bound item expressions.
    Items(Vec<Scalar>),
}

/// Completed bound condition and column expressions ready for `Selection` assembly.
pub(crate) struct BoundSelect {
    /// Bound row condition.
    pub condition: Scalar,
    /// Bound projected columns.
    pub columns: BoundColumns,
    /// Deferred regex admission fault, if any.
    pub admission: Option<Box<OperatorFault>>,
}

/// Active phase of binding a `SelectArguments` condition and projected columns.
pub(crate) enum SelectStage<'a> {
    /// Currently binding the `RowCondition::Tested` expression.
    Condition,
    /// Currently binding `SelectedColumns::Items` expressions one by one.
    Values {
        /// Bound condition ready for final `Selection`.
        condition: Scalar,
        /// Remaining select items to bind.
        remaining: &'a [SelectItem],
        /// Bound value expressions accumulated so far.
        bound: Vec<Scalar>,
    },
    /// Ready to return `BoundSelect` immediately.
    Finish {
        /// Bound condition.
        condition: Scalar,
        /// Bound projected columns.
        columns: BoundColumns,
    },
}

/// Resumable state for binding one `SelectArguments` without passing `Compare` into helpers.
pub(crate) struct SelectBinder<'a> {
    /// Original select arguments providing source aliases and column list.
    pub arguments: &'a SelectArguments,
    /// Next expression to descend into.
    pub pending: Option<&'a PlanExpression>,
    /// Explicit continuation stack for the current expression.
    pub frames: Vec<BindFrame<'a>>,
    /// Deferred invalid-pattern fault from `matches`, if any.
    pub admission: Option<Box<OperatorFault>>,
    /// Current binding stage (condition, projected values, or ready to finish).
    pub stage: SelectStage<'a>,
}

/// One non-recursive step result from `bind_select_step`.
pub(crate) enum SelectBindStep {
    /// Selection expressions are fully bound.
    Done(BoundSelect),
    /// Caller must invoke `Compare::bind_globs` with these patterns and resume.
    NeedGlobs(Vec<LiteralText>),
    /// Caller must invoke `Compare::bind` with this function and pattern and resume.
    NeedLiteral(Function, LiteralText),
}
