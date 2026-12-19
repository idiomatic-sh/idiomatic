//! Bind source-column references and scalar calls once before scanning rows.
use super::interface::BindingServicePort;
use super::types::FoldedPredicate;
use crate::compare::collections::functions::interface::FunctionKind;
use crate::compare::concepts::binding::schema::{
    BindFrame, BindingReply, BoundColumns, BoundSelect, LiteralPatterns, SelectBindStep,
    SelectBinder, SelectStage,
};
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::compare::concepts::scalar_literals::interface::ScalarLiteralsServicePort;
use crate::compare::types::BuiltScalar;
use crate::compare::types::{
    AnswerScope, BoundComparison, ExpressionColumn, FoldChain, Function, FunctionCall, Membership,
    MembershipList, PlanConstant, PlanExpression, PlanNumber, PredicateChain, Scalar, SourceAlias,
};
use crate::operands::types::{ProbeMark, RowCondition, SelectedColumns};
use crate::operator_catalog::errors::{InvalidPatternFault, NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::SelectArguments;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::CellKind;
use std::sync::Arc;

/// Transition `binder` to its post-condition columns stage.
fn start_columns(binder: &mut SelectBinder<'_>, condition: Scalar) {
    match &binder.arguments.columns {
        SelectedColumns::All => {
            binder.pending = None;
            binder.stage = SelectStage::Finish {
                condition,
                columns: BoundColumns::All,
            };
        }
        SelectedColumns::Items(items) => {
            let slice = items.as_ref();
            if let Some((first, rest)) = slice.split_first() {
                binder.pending = Some(&first.value);
                binder.stage = SelectStage::Values {
                    condition,
                    remaining: rest,
                    bound: Vec::with_capacity(slice.len()),
                };
            } else {
                binder.pending = None;
                binder.stage = SelectStage::Finish {
                    condition,
                    columns: BoundColumns::Items(Vec::new()),
                };
            }
        }
    }
}

/// Start resumable binding of a `SelectArguments` condition and projected columns.
impl<'a> From<&'a SelectArguments> for SelectBinder<'a> {
    fn from(arguments: &'a SelectArguments) -> Self {
        let mut binder = SelectBinder {
            arguments,
            pending: None,
            frames: Vec::new(),
            admission: None,
            stage: SelectStage::Condition,
        };
        let pushed = match &arguments.probe {
            ProbeMark::Filtered(extra) => Some(extra.as_ref()),
            ProbeMark::Unmarked | ProbeMark::Probed(_) => None,
        };
        match (&arguments.condition, pushed) {
            (RowCondition::Tested(expr), Some(extra)) => {
                binder.frames.push(BindFrame::AndLeft(extra));
                binder.pending = Some(expr.as_ref());
            }
            (RowCondition::Tested(expr), None) => {
                binder.pending = Some(expr.as_ref());
            }
            (RowCondition::Every, Some(extra)) => {
                binder.pending = Some(extra);
            }
            (RowCondition::Every, None) => {
                start_columns(&mut binder, Scalar::Value(CellKind::Flag, 1.into()));
            }
        }
        binder
    }
}

/// Apply a compiled predicate result from `CompareServicePort::bind` / `CompareServicePort::bind_globs` to the top frame.
fn resume_compiled(
    binder: &mut SelectBinder<'_>,
    compiled: Result<BoundComparison, OperatorFault>,
) -> Result<Option<Scalar>, OperatorFault> {
    match binder.frames.pop() {
        Some(BindFrame::AwaitGlobs { target }) => {
            let test = compiled?;
            binder.frames.push(BindFrame::TestTarget(test));
            binder.pending = Some(target);
            Ok(None)
        }
        Some(BindFrame::AwaitLiteral {
            function,
            target,
            arguments,
        }) => match compiled {
            Ok(test) => {
                binder.frames.push(BindFrame::TestTarget(test));
                binder.pending = Some(target);
                Ok(None)
            }
            Err(OperatorFault::InvalidPattern(detail)) if function == Function::Matches => {
                let InvalidPatternFault { pattern, reason } = *detail;
                let _first = binder.admission.get_or_insert_with(|| {
                    Box::new(OperatorFault::InvalidPattern(Box::new(
                        InvalidPatternFault {
                            pattern: pattern.clone(),
                            reason: reason.clone(),
                        },
                    )))
                });
                let reason = Arc::new(reason);
                if let Some((first, rest)) = arguments.split_first() {
                    binder.frames.push(BindFrame::RejectedArgs {
                        pattern,
                        reason,
                        remaining: rest,
                        bound: Vec::with_capacity(arguments.len()),
                    });
                    binder.pending = Some(first);
                    Ok(None)
                } else {
                    Ok(Some(Scalar::RejectedPattern(pattern, reason, Vec::new())))
                }
            }
            Err(other) => Err(other),
        },
        None
        | Some(
            BindFrame::CompareLeft { .. }
            | BindFrame::CompareRight { .. }
            | BindFrame::AndLeft(_)
            | BindFrame::AndRight(_)
            | BindFrame::OrLeft(_)
            | BindFrame::OrRight(_)
            | BindFrame::Not
            | BindFrame::MemberLeft { .. }
            | BindFrame::MemberItems { .. }
            | BindFrame::CallArgs { .. }
            | BindFrame::RejectedArgs { .. }
            | BindFrame::TestTarget(_),
        ) => Err(OperatorFault::WrongBinding),
    }
}

/// Fold a completed `Scalar` into pending continuation frames until either the expression completes
/// or another sub-expression is queued in `binder.pending`.
fn reduce_scalar(
    binder: &mut SelectBinder<'_>,
    mut value: Scalar,
) -> Result<Option<Scalar>, OperatorFault> {
    while let Some(frame) = binder.frames.pop() {
        match frame {
            BindFrame::CompareLeft { comparator, right } => {
                binder.frames.push(BindFrame::CompareRight {
                    comparator,
                    left: value,
                });
                binder.pending = Some(right);
                return Ok(None);
            }
            BindFrame::CompareRight { comparator, left } => {
                value = Scalar::Compare(comparator, Box::new(left), Box::new(value));
            }
            BindFrame::AndLeft(right) => {
                binder.frames.push(BindFrame::AndRight(value));
                binder.pending = Some(right);
                return Ok(None);
            }
            BindFrame::AndRight(left) => {
                value = Scalar::And(Box::new(left), Box::new(value));
            }
            BindFrame::OrLeft(right) => {
                binder.frames.push(BindFrame::OrRight(value));
                binder.pending = Some(right);
                return Ok(None);
            }
            BindFrame::OrRight(left) => {
                value = Scalar::Or(Box::new(left), Box::new(value));
            }
            BindFrame::Not => {
                value = Scalar::Not(Box::new(value));
            }
            BindFrame::MemberLeft { items, membership } => {
                if let Some((first, rest)) = items.split_first() {
                    binder.frames.push(BindFrame::MemberItems {
                        left: value,
                        remaining: rest,
                        bound: Vec::with_capacity(items.len()),
                        membership,
                    });
                    binder.pending = Some(first);
                    return Ok(None);
                }
                value = BuiltScalar::from(MembershipList {
                    subject: value,
                    items: Vec::new(),
                    membership,
                })
                .0;
            }
            BindFrame::TestTarget(test) => {
                value = Scalar::Test(test, Box::new(value), AnswerScope::Shared);
            }
            frame @ (BindFrame::MemberItems { .. }
            | BindFrame::CallArgs { .. }
            | BindFrame::RejectedArgs { .. }) => {
                let Some(done) = reduce_list_frame(binder, frame, value)? else {
                    return Ok(None);
                };
                value = done;
            }
            BindFrame::AwaitGlobs { .. } | BindFrame::AwaitLiteral { .. } => {
                return Err(OperatorFault::WrongBinding);
            }
        }
    }
    Ok(Some(value))
}

/// Append one bound item to a list-accumulating frame (`MemberItems`, `CallArgs`, or `RejectedArgs`).
fn reduce_list_frame<'a>(
    binder: &mut SelectBinder<'a>,
    frame: BindFrame<'a>,
    value: Scalar,
) -> Result<Option<Scalar>, OperatorFault> {
    match frame {
        BindFrame::MemberItems {
            left,
            remaining,
            mut bound,
            membership,
        } => {
            bound.push(value);
            if let Some((next, rest)) = remaining.split_first() {
                binder.frames.push(BindFrame::MemberItems {
                    left,
                    remaining: rest,
                    bound,
                    membership,
                });
                binder.pending = Some(next);
                Ok(None)
            } else {
                Ok(Some(
                    BuiltScalar::from(MembershipList {
                        subject: left,
                        items: bound,
                        membership,
                    })
                    .0,
                ))
            }
        }
        BindFrame::CallArgs {
            function,
            remaining,
            mut bound,
        } => {
            bound.push(value);
            if let Some((next, rest)) = remaining.split_first() {
                binder.frames.push(BindFrame::CallArgs {
                    function,
                    remaining: rest,
                    bound,
                });
                binder.pending = Some(next);
                Ok(None)
            } else {
                Ok(Some(Scalar::Call(function, bound)))
            }
        }
        BindFrame::RejectedArgs {
            pattern,
            reason,
            remaining,
            mut bound,
        } => {
            bound.push(value);
            if let Some((next, rest)) = remaining.split_first() {
                binder.frames.push(BindFrame::RejectedArgs {
                    pattern,
                    reason,
                    remaining: rest,
                    bound,
                });
                binder.pending = Some(next);
                Ok(None)
            } else {
                Ok(Some(Scalar::RejectedPattern(pattern, reason, bound)))
            }
        }
        BindFrame::CompareLeft { .. }
        | BindFrame::CompareRight { .. }
        | BindFrame::AndLeft(_)
        | BindFrame::AndRight(_)
        | BindFrame::OrLeft(_)
        | BindFrame::OrRight(_)
        | BindFrame::Not
        | BindFrame::MemberLeft { .. }
        | BindFrame::TestTarget(_)
        | BindFrame::AwaitGlobs { .. }
        | BindFrame::AwaitLiteral { .. } => Err(OperatorFault::WrongBinding),
    }
}

/// Resume an expression traversal with the same dictionary across binding requests.
#[derive(Clone)]
pub(super) struct BindingService<I, W> {
    /// Recorder selected by the worker owner.
    kit: I,
    /// The same dictionary service used by the other preparation steps.
    words: W,
}

impl<I, W: InternServicePort> BindingWordsServicePort for BindingService<I, W> {
    type Words = W;
    fn literals(&self) -> &W {
        &self.words
    }
}

impl<I: Instruments, W: InternServicePort> BindingServicePort for BindingService<I, W> {
    fn bind_select_step(
        &self,
        binder: &mut SelectBinder<'_>,
        reply: BindingReply,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<SelectBindStep, OperatorFault> {
        let compiled = match reply {
            BindingReply::Start => None,
            BindingReply::Compiled(answer) => Some(answer),
        };
        let kit = &self.kit;
        let point = concat!(module_path!(), stringify!(::bind_select_step)).into();
        let start = kit.enter(point);
        let result = self
            .step_select_inner(binder, compiled, shapes, symbols)
            .map_err(|later| binder.admission.take().map_or(later, |first| *first));
        let outcome = match &result {
            Ok(SelectBindStep::Done(_)) => stringify!(Done),
            Ok(SelectBindStep::NeedGlobs(_)) => stringify!(NeedGlobs),
            Ok(SelectBindStep::NeedLiteral(_, _)) => stringify!(NeedLiteral),
            Err(_) => stringify!(Failed),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        result
    }
}

impl From<Scalar> for FoldedPredicate {
    fn from(expression: Scalar) -> Self {
        Self(fold_membership(expression))
    }
}

/// Flatten nested `Or` chains iteratively without deep recursion and fold homogeneous equalities
/// into `Scalar::MemberSet(..., Inside)` (and symmetrically `And` of `!=` into `OutsidePresent`).
fn fold_membership(expr: Scalar) -> Scalar {
    match expr {
        Scalar::Or(left, right) => {
            let mut stack = vec![*right, *left];
            let mut leaves = Vec::new();
            while let Some(current) = stack.pop() {
                match current {
                    Scalar::Or(inner_left, inner_right) => {
                        stack.push(*inner_right);
                        stack.push(*inner_left);
                    }
                    other @ (Scalar::Column(..)
                    | Scalar::Value(..)
                    | Scalar::Compare(..)
                    | Scalar::And(..)
                    | Scalar::Not(_)
                    | Scalar::Member(..)
                    | Scalar::MemberSet(..)
                    | Scalar::Test(..)
                    | Scalar::RejectedPattern(..)
                    | Scalar::Call(..)) => leaves.push(fold_membership(other)),
                }
            }
            BuiltScalar::from(PredicateChain {
                leaves,
                chain: FoldChain::Disjunction,
            })
            .0
        }
        Scalar::And(left, right) => {
            let mut stack = vec![*right, *left];
            let mut leaves = Vec::new();
            while let Some(current) = stack.pop() {
                match current {
                    Scalar::And(inner_left, inner_right) => {
                        stack.push(*inner_right);
                        stack.push(*inner_left);
                    }
                    other @ (Scalar::Column(..)
                    | Scalar::Value(..)
                    | Scalar::Compare(..)
                    | Scalar::Or(..)
                    | Scalar::Not(_)
                    | Scalar::Member(..)
                    | Scalar::MemberSet(..)
                    | Scalar::Test(..)
                    | Scalar::RejectedPattern(..)
                    | Scalar::Call(..)) => leaves.push(fold_membership(other)),
                }
            }
            BuiltScalar::from(PredicateChain {
                leaves,
                chain: FoldChain::Conjunction,
            })
            .0
        }
        Scalar::Not(inner) => Scalar::Not(Box::new(fold_membership(*inner))),
        Scalar::Compare(op, left, right) => Scalar::Compare(
            op,
            Box::new(fold_membership(*left)),
            Box::new(fold_membership(*right)),
        ),
        Scalar::Member(left, items, membership) => Scalar::Member(
            Box::new(fold_membership(*left)),
            items.into_iter().map(fold_membership).collect(),
            membership,
        ),
        Scalar::MemberSet(left, kind, set, membership) => {
            Scalar::MemberSet(Box::new(fold_membership(*left)), kind, set, membership)
        }
        Scalar::Test(test, left, scope) => {
            Scalar::Test(test, Box::new(fold_membership(*left)), scope)
        }
        Scalar::RejectedPattern(pattern, reason, args) => Scalar::RejectedPattern(
            pattern,
            reason,
            args.into_iter().map(fold_membership).collect(),
        ),
        Scalar::Call(function, args) => {
            Scalar::Call(function, args.into_iter().map(fold_membership).collect())
        }
        leaf @ (Scalar::Column(..) | Scalar::Value(..)) => leaf,
    }
}

/// Complete one top-level expression (`Condition` or one `Values` item) and advance `binder.stage`.
fn finish_stage_expr(
    binder: &mut SelectBinder<'_>,
    done_expr: Scalar,
) -> Result<Option<BoundSelect>, OperatorFault> {
    let FoldedPredicate(done_expr) = FoldedPredicate::from(done_expr);
    match std::mem::replace(&mut binder.stage, SelectStage::Condition) {
        SelectStage::Condition => {
            start_columns(binder, done_expr);
            Ok(None)
        }
        SelectStage::Values {
            condition,
            remaining,
            mut bound,
        } => {
            bound.push(done_expr);
            if let Some((next, rest)) = remaining.split_first() {
                binder.stage = SelectStage::Values {
                    condition,
                    remaining: rest,
                    bound,
                };
                binder.pending = Some(&next.value);
                Ok(None)
            } else {
                Ok(Some(BoundSelect {
                    condition,
                    columns: BoundColumns::Items(bound),
                    admission: binder.admission.take(),
                }))
            }
        }
        SelectStage::Finish { .. } => Err(OperatorFault::WrongBinding),
    }
}

impl<Owner: BindingWordsServicePort> ScalarLiteralsServicePort for Owner {
    fn column<'a>(
        &self,
        column: &ExpressionColumn,
        shapes: &[&Shape],
        aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
        symbols: &mut Dictionary,
    ) -> Result<Scalar, OperatorFault> {
        let mut matched = None;
        for (source_index, (alias, shape)) in aliases.zip(shapes).enumerate() {
            if matches!(column.alias, SourceAlias::Unwritten)
                || *alias == column.alias
                || (shapes.len() == 1 && matches!(alias, SourceAlias::Unwritten))
            {
                matched = Some(*shape);
                if let Ok(id) = ColumnNumber::try_from((*shape, column.column.as_ref().into())) {
                    let index = usize::try_from(u32::from(id))
                        .map_err(|_overflow| OperatorFault::MissingInput)?;
                    let kind = shape
                        .as_ref()
                        .get(index)
                        .ok_or(OperatorFault::MissingInput)?
                        .kind;
                    return Ok(Scalar::Column(source_index.into(), id, kind));
                }
            }
        }
        if matches!(column.alias, SourceAlias::Unwritten) {
            Ok(self.literal(symbols, column.column.as_ref().as_bytes().into()))
        } else {
            Err(match matched {
                Some(shape) => OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                    name: column.column.clone(),
                    shape: shape.clone(),
                })),
                None => OperatorFault::MissingInput,
            })
        }
    }
    fn literal(&self, symbols: &mut Dictionary, text: TextBytes<'_>) -> Scalar {
        Scalar::Value(
            CellKind::Symbol,
            u64::from(u32::from(InternServicePort::intern(
                self.literals(),
                symbols,
                text,
            )))
            .into(),
        )
    }
}

impl<I: Instruments, W: InternServicePort> BindingService<I, W> {
    /// Retain a single word resolver across resumed binding steps.
    pub(super) const fn new(kit: I, words: W) -> Self {
        Self { kit, words }
    }

    /// Hoist a literal predicate or start binding the call's arguments.
    fn descend_call<'a>(
        &self,
        binder: &mut SelectBinder<'a>,
        expression: &'a FunctionCall,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<Option<Result<Scalar, SelectBindStep>>, OperatorFault> {
        let aliases = binder.arguments.sources.iter().map(|source| &source.alias);
        if expression.function == Function::GlobAny
            && let [left, PlanExpression::List(items)] = &*expression.arguments
        {
            let LiteralPatterns(patterns) = LiteralPatterns::try_from(items.as_slice())?;
            binder.frames.push(BindFrame::AwaitGlobs { target: left });
            return Ok(Some(Err(SelectBindStep::NeedGlobs(patterns))));
        }
        if matches!(
            FunctionKind::from(expression.function),
            FunctionKind::Predicate
        ) && let [left, right] = &*expression.arguments
        {
            match right {
                PlanExpression::Literal(PlanConstant::Text(text)) => {
                    binder.frames.push(BindFrame::AwaitLiteral {
                        function: expression.function,
                        target: left,
                        arguments: &expression.arguments,
                    });
                    return Ok(Some(Err(SelectBindStep::NeedLiteral(
                        expression.function,
                        text.clone(),
                    ))));
                }
                PlanExpression::Number(PlanNumber::Whole(number))
                | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(number))) => {
                    if expression.function == Function::FloatTextGreaterOrEqual {
                        return Ok(Some(Ok(Scalar::Value(CellKind::Flag, 0.into()))));
                    }
                    binder.frames.push(BindFrame::AwaitLiteral {
                        function: expression.function,
                        target: left,
                        arguments: &expression.arguments,
                    });
                    return Ok(Some(Err(SelectBindStep::NeedLiteral(
                        expression.function,
                        i64::from(*number).to_string().into(),
                    ))));
                }
                PlanExpression::Column(reference)
                    if matches!(reference.alias, SourceAlias::Unwritten)
                        && matches!(
                            self.column(reference, shapes, aliases, symbols),
                            Ok(Scalar::Value(CellKind::Symbol, _))
                        ) =>
                {
                    binder.frames.push(BindFrame::AwaitLiteral {
                        function: expression.function,
                        target: left,
                        arguments: &expression.arguments,
                    });
                    return Ok(Some(Err(SelectBindStep::NeedLiteral(
                        expression.function,
                        reference.column.as_ref().to_owned().into(),
                    ))));
                }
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
                | PlanExpression::Or(_) => {}
            }
        }
        if let Some((first, rest)) = expression.arguments.split_first() {
            binder.frames.push(BindFrame::CallArgs {
                function: expression.function,
                remaining: rest,
                bound: Vec::with_capacity(expression.arguments.len()),
            });
            binder.pending = Some(first);
            Ok(None)
        } else {
            Ok(Some(Ok(Scalar::Call(expression.function, Vec::new()))))
        }
    }
    /// Bind a leaf, request a compiler, or schedule the next child on the traversal stack.
    fn descend_expression<'a>(
        &self,
        binder: &mut SelectBinder<'a>,
        expr: &'a PlanExpression,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<Option<Result<Scalar, SelectBindStep>>, OperatorFault> {
        let aliases = binder.arguments.sources.iter().map(|source| &source.alias);
        match expr {
            PlanExpression::Column(reference) => {
                Ok(Some(Ok(self.column(reference, shapes, aliases, symbols)?)))
            }
            PlanExpression::Literal(PlanConstant::Text(text)) => Ok(Some(Ok(
                self.literal(symbols, text.as_ref().as_bytes().into())
            ))),
            PlanExpression::Number(PlanNumber::Whole(number))
            | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(number))) => {
                Ok(Some(Ok(Scalar::Value(
                    CellKind::Number,
                    i64::from(*number).cast_unsigned().into(),
                ))))
            }
            PlanExpression::Compare(cmp) => {
                binder.frames.push(BindFrame::CompareLeft {
                    comparator: cmp.comparator,
                    right: &cmp.right,
                });
                binder.pending = Some(&cmp.left);
                Ok(None)
            }
            PlanExpression::And(pair) => {
                binder.frames.push(BindFrame::AndLeft(&pair.right));
                binder.pending = Some(&pair.left);
                Ok(None)
            }
            PlanExpression::Or(pair) => {
                binder.frames.push(BindFrame::OrLeft(&pair.right));
                binder.pending = Some(&pair.left);
                Ok(None)
            }
            PlanExpression::Not(operand) => {
                binder.frames.push(BindFrame::Not);
                binder.pending = Some(operand);
                Ok(None)
            }
            PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
                let PlanExpression::List(items) = pair.right.as_ref() else {
                    return Err(OperatorFault::WrongBinding);
                };
                let membership = if matches!(expr, PlanExpression::NotIn(_)) {
                    Membership::Outside
                } else {
                    Membership::Inside
                };
                binder
                    .frames
                    .push(BindFrame::MemberLeft { items, membership });
                binder.pending = Some(&pair.left);
                Ok(None)
            }
            PlanExpression::Call(expression) => {
                self.descend_call(binder, expression, shapes, symbols)
            }
            PlanExpression::List(_)
            | PlanExpression::Literal(_)
            | PlanExpression::Number(PlanNumber::Fraction(_)) => Err(OperatorFault::WrongBinding),
        }
    }
    /// Resume traversal up to the next compiler request or completed selection.
    fn step_select_inner(
        &self,
        binder: &mut SelectBinder<'_>,
        compiled: Option<Result<BoundComparison, OperatorFault>>,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<SelectBindStep, OperatorFault> {
        let mut ready = if let Some(res) = compiled {
            resume_compiled(binder, res)?
        } else {
            None
        };
        loop {
            if let Some(value) = ready.take() {
                if let Some(done_expr) = reduce_scalar(binder, value)?
                    && let Some(finished) = finish_stage_expr(binder, done_expr)?
                {
                    return Ok(SelectBindStep::Done(finished));
                }
                continue;
            }
            if let Some(expr) = binder.pending.take() {
                match self.descend_expression(binder, expr, shapes, symbols)? {
                    Some(Ok(leaf)) => ready = Some(leaf),
                    Some(Err(need)) => return Ok(need),
                    None => {}
                }
                continue;
            }
            match std::mem::replace(&mut binder.stage, SelectStage::Condition) {
                SelectStage::Finish { condition, columns } => {
                    return Ok(SelectBindStep::Done(BoundSelect {
                        condition,
                        columns,
                        admission: binder.admission.take(),
                    }));
                }
                SelectStage::Condition | SelectStage::Values { .. } => {
                    return Err(OperatorFault::WrongBinding);
                }
            }
        }
    }
}
