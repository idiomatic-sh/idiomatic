// ignore: idiomatic.arch/file-length - scalar expression binder state machine (descend/resume/finish across PlanExpression variants) is one cohesive unit; splitting would drill mutable BindingState across files
//! Bind source-column references and scalar calls once before scanning rows.
use crate::compare::types::{
    ExpressionColumn, LiteralText, PlanConstant, PlanExpression, Scalar, SourceAlias,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::Intern;
use ryo_table::{CellKind, Shape};

/// Resolve a qualified column, or preserve an unqualified literal name.
pub(crate) fn column<'a>(
    column: &ExpressionColumn,
    shapes: &[&Shape],
    aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
    symbols: &mut impl Intern,
) -> Result<Scalar, OperatorFault> {
    let mut matched = None;
    for (source_index, (alias, shape)) in aliases.zip(shapes).enumerate() {
        if matches!(column.alias, SourceAlias::Unwritten)
            || *alias == column.alias
            || (shapes.len() == 1 && matches!(alias, SourceAlias::Unwritten))
        {
            matched = Some(*shape);
            if let Ok(id) =
                ryo_table::table::service::column_number(shape, column.column.as_ref().into())
            {
                let index = usize::try_from(u32::from(id))
                    .map_err(|_overflow| OperatorFault::MissingInput)?;
                let kind = ryo_table::table::service::columns(shape)
                    .get(index)
                    .ok_or(OperatorFault::MissingInput)?
                    .kind;
                return Ok(Scalar::Column(source_index.into(), id, kind));
            }
        }
    }
    if matches!(column.alias, SourceAlias::Unwritten) {
        Ok(literal(symbols, column.column.as_ref().as_bytes().into()))
    } else {
        Err(match matched {
            Some(shape) => OperatorFault::NoColumnNamed {
                name: column.column.clone(),
                shape: shape.clone(),
            },
            None => OperatorFault::MissingInput,
        })
    }
}

/// Extract literal glob patterns from a `glob_any` argument list.
pub(crate) fn glob_patterns(items: &[PlanExpression]) -> Result<Vec<LiteralText>, OperatorFault> {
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
        .collect()
}

/// Intern a literal once during binding.
pub(crate) fn literal(symbols: &mut impl Intern, text: ryo_symbols::TextBytes<'_>) -> Scalar {
    Scalar::Value(
        CellKind::Symbol,
        u64::from(u32::from(symbols.intern(text))).into(),
    )
}

/// Compile a membership predicate into a `SymbolSet` bitset when all items are homogeneous literals.
fn build_member(
    left: Scalar,
    items: Vec<Scalar>,
    membership: crate::compare::types::Membership,
) -> Scalar {
    if items.is_empty() {
        return Scalar::MemberSet(
            Box::new(left),
            CellKind::Symbol,
            crate::compare::service::build_symbol_set(&[]),
            membership,
        );
    }
    let homogeneous = match items.first() {
        Some(Scalar::Value(kind @ (CellKind::Symbol | CellKind::Number), _)) => {
            let expected = *kind;
            let mut words = Vec::with_capacity(items.len());
            let mut all_match = true;
            for item in &items {
                if let Scalar::Value(item_kind, word) = item
                    && *item_kind == expected
                {
                    words.push(*word);
                } else {
                    all_match = false;
                    break;
                }
            }
            all_match.then_some((expected, words))
        }
        _ => None,
    };
    if let Some((kind, words)) = homogeneous {
        Scalar::MemberSet(
            Box::new(left),
            kind,
            crate::compare::service::build_symbol_set(&words),
            membership,
        )
    } else {
        Scalar::Member(Box::new(left), items, membership)
    }
}

/// Transition `binder` to its post-condition columns stage.
fn start_columns(binder: &mut super::schema::SelectBinder<'_>, condition: Scalar) {
    use super::schema::{BoundColumns, SelectStage};
    use crate::operator_catalog::concepts::arguments::types::SelectedColumns;
    match &binder.arguments.columns {
        SelectedColumns::All => {
            binder.pending = None;
            binder.stage = SelectStage::Finish {
                condition,
                columns: BoundColumns::All,
            };
        }
        SelectedColumns::Items(items) => {
            let slice = items.as_ref().0.as_ref();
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
pub(crate) fn begin_select(
    arguments: &crate::operator_catalog::collections::operators::select::types::SelectArguments,
) -> super::schema::SelectBinder<'_> {
    use super::schema::{SelectBinder, SelectStage};
    use crate::operator_catalog::concepts::arguments::types::RowCondition;
    let mut binder = SelectBinder {
        arguments,
        pending: None,
        frames: Vec::new(),
        admission: None,
        stage: SelectStage::Condition,
    };
    match &arguments.condition {
        RowCondition::Tested(expr) => {
            binder.pending = Some(crate::compare::service::expression(expr));
        }
        RowCondition::Every => start_columns(&mut binder, Scalar::Value(CellKind::Flag, 1.into())),
    }
    binder
}

/// Apply a compiled predicate result from `Compare::bind` / `Compare::bind_globs` to the top frame.
fn resume_compiled(
    binder: &mut super::schema::SelectBinder<'_>,
    compiled: Result<crate::compare::types::BoundComparison, OperatorFault>,
) -> Result<Option<Scalar>, OperatorFault> {
    use super::schema::BindFrame;
    use crate::compare::types::Function;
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
            Err(OperatorFault::InvalidPattern { pattern, reason })
                if function == Function::Matches =>
            {
                let _first = binder.admission.get_or_insert_with(|| {
                    Box::new(OperatorFault::InvalidPattern {
                        pattern: pattern.clone(),
                        reason: reason.clone(),
                    })
                });
                let reason = std::sync::Arc::new(reason);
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

/// Descend a function call expression, hoisting constant predicate right-hand operands to `Test`.
fn descend_call<'a>(
    binder: &mut super::schema::SelectBinder<'a>,
    expression: &'a crate::compare::types::FunctionCall,
    shapes: &[&Shape],
    symbols: &mut impl Intern,
) -> Result<Option<Result<Scalar, super::schema::SelectBindStep>>, OperatorFault> {
    use super::schema::{BindFrame, SelectBindStep};
    use crate::compare::collections::functions::interface::FunctionOperation;
    use crate::compare::types::{Function, PlanNumber};
    let aliases = binder.arguments.sources.iter().map(|source| &source.alias);
    if expression.function == Function::GlobAny
        && let [left, PlanExpression::List(items)] = &*expression.arguments
    {
        let patterns = glob_patterns(items)?;
        binder.frames.push(BindFrame::AwaitGlobs { target: left });
        return Ok(Some(Err(SelectBindStep::NeedGlobs(patterns))));
    }
    if matches!(
        crate::compare::service::scalar_function(expression.function).operation,
        FunctionOperation::Predicate(_)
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
                        column(reference, shapes, aliases, symbols),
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

/// Descend one `PlanExpression` node, returning either a ready leaf `Scalar`, a `Compare` request,
/// or `None` after pushing a frame and setting `binder.pending`.
fn descend_expression<'a>(
    binder: &mut super::schema::SelectBinder<'a>,
    expr: &'a PlanExpression,
    shapes: &[&Shape],
    symbols: &mut impl Intern,
) -> Result<Option<Result<Scalar, super::schema::SelectBindStep>>, OperatorFault> {
    use super::schema::BindFrame;
    use crate::compare::types::{Membership, PlanNumber};
    let aliases = binder.arguments.sources.iter().map(|source| &source.alias);
    match expr {
        PlanExpression::Column(reference) => {
            Ok(Some(Ok(column(reference, shapes, aliases, symbols)?)))
        }
        PlanExpression::Literal(PlanConstant::Text(text)) => {
            Ok(Some(Ok(literal(symbols, text.as_ref().as_bytes().into()))))
        }
        PlanExpression::Number(PlanNumber::Whole(number))
        | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(number))) => Ok(Some(Ok(
            Scalar::Value(CellKind::Number, i64::from(*number).cast_unsigned().into()),
        ))),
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
        PlanExpression::Call(expression) => descend_call(binder, expression, shapes, symbols),
        PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Number(PlanNumber::Fraction(_)) => Err(OperatorFault::WrongBinding),
    }
}

/// Fold a completed `Scalar` into pending continuation frames until either the expression completes
/// or another sub-expression is queued in `binder.pending`.
fn reduce_scalar(
    binder: &mut super::schema::SelectBinder<'_>,
    mut value: Scalar,
) -> Result<Option<Scalar>, OperatorFault> {
    use super::schema::BindFrame;
    use crate::compare::types::AnswerScope;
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
                value = build_member(value, Vec::new(), membership);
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
    binder: &mut super::schema::SelectBinder<'a>,
    frame: super::schema::BindFrame<'a>,
    value: Scalar,
) -> Result<Option<Scalar>, OperatorFault> {
    use super::schema::BindFrame;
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
                Ok(Some(build_member(left, bound, membership)))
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

/// Advance `binder` until it either finishes the `BoundSelect` or needs a `Compare` compilation.
pub(crate) fn step_select(
    binder: &mut super::schema::SelectBinder<'_>,
    compiled: Option<Result<crate::compare::types::BoundComparison, OperatorFault>>,
    shapes: &[&Shape],
    symbols: &mut impl Intern,
) -> Result<super::schema::SelectBindStep, OperatorFault> {
    let outcome = step_select_inner(binder, compiled, shapes, symbols);
    outcome.map_err(|later| binder.admission.take().map_or(later, |first| *first))
}

/// Complete one top-level expression (`Condition` or one `Values` item) and advance `binder.stage`.
fn finish_stage_expr(
    binder: &mut super::schema::SelectBinder<'_>,
    done_expr: Scalar,
) -> Result<Option<super::schema::BoundSelect>, OperatorFault> {
    use super::schema::{BoundColumns, BoundSelect, SelectStage};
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

/// Inner worker for `step_select` before mapping deferred admission faults.
fn step_select_inner(
    binder: &mut super::schema::SelectBinder<'_>,
    compiled: Option<Result<crate::compare::types::BoundComparison, OperatorFault>>,
    shapes: &[&Shape],
    symbols: &mut impl Intern,
) -> Result<super::schema::SelectBindStep, OperatorFault> {
    use super::schema::{BoundSelect, SelectBindStep, SelectStage};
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
            match descend_expression(binder, expr, shapes, symbols)? {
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

/// Bind a call expression using pure literal compilation (for unit tests).
#[cfg(test)]
fn bind_pure_call<'a>(
    expression: &crate::compare::types::FunctionCall,
    shapes: &[&Shape],
    aliases: &(impl Iterator<Item = &'a SourceAlias> + Clone),
    symbols: &mut impl Intern,
    admission: &mut Option<Box<OperatorFault>>,
) -> Result<Scalar, OperatorFault> {
    use crate::compare::types::{AnswerScope, BoundComparison, BoundPredicate, Function};
    let bound = if expression.function == Function::GlobAny
        && let [left, PlanExpression::List(items)] = &*expression.arguments
    {
        let patterns = glob_patterns(items)?;
        let program = crate::compare::concepts::glob_matching::service::bind(patterns.iter().map(
            |pattern| crate::compare::concepts::glob_pattern::types::GlobText(pattern.as_ref()),
        ));
        Ok(Scalar::Test(
            BoundComparison::from(BoundPredicate::Globs(program)),
            Box::new(bind_pure(
                left,
                shapes,
                aliases.clone(),
                symbols,
                admission,
            )?),
            AnswerScope::Shared,
        ))
    } else if matches!(
        crate::compare::service::scalar_function(expression.function).operation,
        crate::compare::collections::functions::interface::FunctionOperation::Predicate(_)
    ) && let [left, PlanExpression::Literal(PlanConstant::Text(right))] =
        &*expression.arguments
    {
        crate::compare::service::bind_literal(expression.function, right.as_ref().as_bytes().into())
            .and_then(|test| {
                Ok(Scalar::Test(
                    test,
                    Box::new(bind_pure(
                        left,
                        shapes,
                        aliases.clone(),
                        symbols,
                        admission,
                    )?),
                    AnswerScope::Shared,
                ))
            })
    } else {
        let mut arguments = Vec::with_capacity(expression.arguments.len());
        for value in &expression.arguments {
            arguments.push(bind_pure(
                value,
                shapes,
                aliases.clone(),
                symbols,
                admission,
            )?);
        }
        Ok(Scalar::Call(expression.function, arguments))
    };
    match bound {
        Err(OperatorFault::InvalidPattern { pattern, reason })
            if expression.function == Function::Matches =>
        {
            let _first = admission.get_or_insert_with(|| {
                Box::new(OperatorFault::InvalidPattern {
                    pattern: pattern.clone(),
                    reason: reason.clone(),
                })
            });
            let mut arguments = Vec::with_capacity(expression.arguments.len());
            for value in &expression.arguments {
                arguments.push(bind_pure(
                    value,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?);
            }
            Ok(Scalar::RejectedPattern(
                pattern,
                std::sync::Arc::new(reason),
                arguments,
            ))
        }
        other => other,
    }
}

/// Resolve column aliases and bind literal patterns using pure literal compilation (for unit tests).
#[cfg(test)]
pub(crate) fn bind_pure<'a>(
    expr: &PlanExpression,
    shapes: &[&Shape],
    aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
    symbols: &mut impl Intern,
    admission: &mut Option<Box<OperatorFault>>,
) -> Result<Scalar, OperatorFault> {
    use crate::compare::types::{Membership, PlanNumber};
    Ok(match expr {
        PlanExpression::Column(reference) => return column(reference, shapes, aliases, symbols),
        PlanExpression::Literal(PlanConstant::Text(text)) => {
            literal(symbols, text.as_ref().as_bytes().into())
        }
        PlanExpression::Number(PlanNumber::Whole(number))
        | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(number))) => {
            Scalar::Value(
                CellKind::Number,
                (i64::from(*number).cast_unsigned()).into(),
            )
        }
        PlanExpression::Compare(cmp) => Scalar::Compare(
            cmp.comparator,
            Box::new(bind_pure(
                &cmp.left,
                shapes,
                aliases.clone(),
                symbols,
                admission,
            )?),
            Box::new(bind_pure(&cmp.right, shapes, aliases, symbols, admission)?),
        ),
        PlanExpression::And(pair) => Scalar::And(
            Box::new(bind_pure(
                &pair.left,
                shapes,
                aliases.clone(),
                symbols,
                admission,
            )?),
            Box::new(bind_pure(&pair.right, shapes, aliases, symbols, admission)?),
        ),
        PlanExpression::Or(pair) => Scalar::Or(
            Box::new(bind_pure(
                &pair.left,
                shapes,
                aliases.clone(),
                symbols,
                admission,
            )?),
            Box::new(bind_pure(&pair.right, shapes, aliases, symbols, admission)?),
        ),
        PlanExpression::Not(operand) => Scalar::Not(Box::new(bind_pure(
            operand, shapes, aliases, symbols, admission,
        )?)),
        PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
            let PlanExpression::List(items) = pair.right.as_ref() else {
                return Err(OperatorFault::WrongBinding);
            };
            let left = bind_pure(&pair.left, shapes, aliases.clone(), symbols, admission)?;
            let mut bound_items = Vec::with_capacity(items.len());
            for item in items {
                bound_items.push(bind_pure(
                    item,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?);
            }
            build_member(
                left,
                bound_items,
                if matches!(expr, PlanExpression::NotIn(_)) {
                    Membership::Outside
                } else {
                    Membership::Inside
                },
            )
        }
        PlanExpression::Call(expression) => {
            return bind_pure_call(expression, shapes, &aliases, symbols, admission);
        }
        PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Number(PlanNumber::Fraction(_)) => {
            return Err(OperatorFault::WrongBinding);
        }
    })
}

impl<R: crate::run::concepts::resources::interface::Resources> super::interface::ScalarWords for R {
    fn path(&self, file: ryo_table::CellWord) -> ryo_symbols::TextBytes<'_> {
        crate::run::concepts::resources::interface::Resources::path(self, file)
    }
    fn symbols(&mut self) -> &mut ryo_symbols::Dictionary {
        crate::run::concepts::resources::interface::Resources::symbols(self)
    }
}
