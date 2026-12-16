//! Resumable scalar-expression and select-binding state schemas.
use crate::compare::types::RegexReason;
use crate::compare::types::{
    BoundComparison, Comparator, Function, LiteralText, Membership, PlanConstant, PlanExpression,
    Scalar,
};
use crate::operands::types::SelectItem;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectArguments;
use std::sync::Arc;

/// Explicit continuation frame for iterative expression binding.
#[derive(Debug)]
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
    /// Suspended awaiting `CompareServicePort::bind_globs` before binding `target`.
    AwaitGlobs {
        /// Target expression to bind once globs compile.
        target: &'a PlanExpression,
    },
    /// Suspended awaiting `CompareServicePort::bind` before binding `target` or fallback `arguments`.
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
#[derive(Debug)]
pub(crate) enum BoundColumns {
    /// Expand every distinct column across the input shapes.
    All,
    /// Explicitly bound item expressions.
    Items(Vec<Scalar>),
}

/// Completed bound condition and column expressions ready for `Selection` assembly.
#[derive(Debug)]
pub struct BoundSelect {
    /// Bound row condition.
    pub(crate) condition: Scalar,
    /// Bound projected columns.
    pub(crate) columns: BoundColumns,
    /// Deferred regex admission fault, if any.
    pub(crate) admission: Option<Box<OperatorFault>>,
}

/// Active phase of binding a `SelectArguments` condition and projected columns.
#[derive(Debug)]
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

/// Resumable state for binding one `SelectArguments` without passing `CompareServicePort` into helpers.
#[derive(Debug)]
pub struct SelectBinder<'a> {
    /// Original select arguments providing source aliases and column list.
    pub(crate) arguments: &'a SelectArguments,
    /// Next expression to descend into.
    pub(crate) pending: Option<&'a PlanExpression>,
    /// Explicit continuation stack for the current expression.
    pub(crate) frames: Vec<BindFrame<'a>>,
    /// Deferred invalid-pattern fault from `matches`, if any.
    pub(crate) admission: Option<Box<OperatorFault>>,
    /// Current binding stage (condition, projected values, or ready to finish).
    pub(crate) stage: SelectStage<'a>,
}

/// One non-recursive step result from `bind_select_step`.
#[derive(Debug)]
pub enum SelectBindStep {
    /// Selection expressions are fully bound.
    Done(BoundSelect),
    /// Caller must invoke `CompareServicePort::bind_globs` with these patterns and resume.
    NeedGlobs(Vec<LiteralText>),
    /// Caller must invoke `CompareServicePort::bind` with this function and pattern and resume.
    NeedLiteral(Function, LiteralText),
}

/// Input supplied when starting a binding or resuming a compiler request.
#[derive(Debug)]
pub enum BindingReply {
    /// The traversal has not requested a compiled expression yet.
    Start,
    /// The result of the immediately preceding request.
    Compiled(Result<BoundComparison, OperatorFault>),
}

impl From<Option<Result<BoundComparison, OperatorFault>>> for BindingReply {
    fn from(result: Option<Result<BoundComparison, OperatorFault>>) -> Self {
        result.map_or(Self::Start, Self::Compiled)
    }
}

/// Expose only the original select arguments to alternative binders.
impl AsRef<SelectArguments> for SelectBinder<'_> {
    fn as_ref(&self) -> &SelectArguments {
        self.arguments
    }
}

/// Validated alternatives in authored order for a glob predicate.
pub(super) struct LiteralPatterns(pub Vec<LiteralText>);

/// Extract literal glob patterns from a `glob_any` argument list.
impl TryFrom<&[PlanExpression]> for LiteralPatterns {
    type Error = OperatorFault;
    fn try_from(items: &[PlanExpression]) -> Result<Self, Self::Error> {
        items
            .iter()
            .map(|item| match item {
                PlanExpression::Literal(PlanConstant::Text(text)) => Ok(text.clone()),
                PlanExpression::And(_)
                | PlanExpression::Call(_)
                | PlanExpression::Column(_)
                | PlanExpression::Compare(_)
                | PlanExpression::In(_)
                | PlanExpression::List(_)
                | PlanExpression::Literal(_)
                | PlanExpression::Not(_)
                | PlanExpression::NotIn(_)
                | PlanExpression::Number(_)
                | PlanExpression::Or(_) => Err(OperatorFault::WrongBinding),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Self)
    }
}
