//! Shared expression, locality, multiplicity, and graph-edge helpers for unfolding passes.

use crate::expansion::types::Steps;
use crate::lower::concepts::unfold::types::{
    FilterKind, FilterPurity, LocalityStatus, MultiplicitySafety,
};
use crate::partition::types::BaseUse;
use ryo_operators::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, FunctionCall, PlanConstant, PlanExpression,
    RowComparison, SourceAlias,
};
use ryo_operators::operands::types::{CountMark, CountedRows};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::RowScope;
use ryo_tree::tree_read::types::Presence;

/// Reports whether `expr` is pure and total (safe to reorder or fuse without changing fault behavior).
pub(super) fn expr_purity(expr: &PlanExpression) -> FilterPurity {
    let pure = match expr {
        PlanExpression::Column(_)
        | PlanExpression::Literal(PlanConstant::Text(_) | PlanConstant::Number(_))
        | PlanExpression::Number(_) => true,
        PlanExpression::Not(inner) => expr_purity(inner) == FilterPurity::Pure,
        PlanExpression::And(pair) | PlanExpression::Or(pair) => {
            expr_purity(&pair.left) == FilterPurity::Pure
                && expr_purity(&pair.right) == FilterPurity::Pure
        }
        PlanExpression::Compare(cmp) => {
            expr_purity(&cmp.left) == FilterPurity::Pure
                && expr_purity(&cmp.right) == FilterPurity::Pure
        }
        PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
            expr_purity(&pair.left) == FilterPurity::Pure
                && matches!(
                    pair.right.as_ref(),
                    PlanExpression::List(items)
                        if items.iter().all(|item| expr_purity(item) == FilterPurity::Pure)
                )
        }
        PlanExpression::Call(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(
            PlanConstant::List(_) | PlanConstant::Map(_) | PlanConstant::Absent,
        ) => false,
    };
    if pure {
        FilterPurity::Pure
    } else {
        FilterPurity::Impure
    }
}

/// Flatten top-level `And` conjuncts of `expr` in left-to-right order.
pub(super) fn flatten_and<'a>(expr: &'a PlanExpression, out: &mut Vec<&'a PlanExpression>) {
    if let PlanExpression::And(pair) = expr {
        flatten_and(&pair.left, out);
        flatten_and(&pair.right, out);
    } else {
        out.push(expr);
    }
}

/// Fold a non-empty list of conjuncts into a left-associated `And` tree.
pub(super) fn fold_and(items: Vec<PlanExpression>) -> Option<PlanExpression> {
    let mut iter = items.into_iter();
    let first = iter.next()?;
    Some(iter.fold(first, |acc, next| {
        PlanExpression::And(ExpressionPair {
            left: Box::new(acc),
            right: Box::new(next),
        })
    }))
}

/// Reports whether `expr` is a scalar constant literal or number.
fn is_literal_value(expr: &PlanExpression) -> Presence {
    if matches!(expr, PlanExpression::Literal(_) | PlanExpression::Number(_)) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Classify a single-side conjunct as negative-only, positive literal filter, or other.
pub(super) fn classify_single_side_conjunct(expr: &PlanExpression) -> FilterKind {
    match expr {
        PlanExpression::Compare(cmp) => {
            let col_vs_lit = (matches!(cmp.left.as_ref(), PlanExpression::Column(_))
                && is_literal_value(&cmp.right) == Presence::Present)
                || (matches!(cmp.right.as_ref(), PlanExpression::Column(_))
                    && is_literal_value(&cmp.left) == Presence::Present);
            if !col_vs_lit {
                return FilterKind::Other;
            }
            match cmp.comparator {
                Comparator::Equal => FilterKind::Positive,
                Comparator::NotEqual => FilterKind::NegativeOnly,
                Comparator::Less
                | Comparator::LessOrEqual
                | Comparator::Greater
                | Comparator::GreaterOrEqual => FilterKind::Other,
            }
        }
        PlanExpression::In(pair)
            if matches!(pair.left.as_ref(), PlanExpression::Column(_))
                && matches!(pair.right.as_ref(), PlanExpression::List(_)) =>
        {
            FilterKind::Positive
        }
        PlanExpression::NotIn(pair)
            if matches!(pair.left.as_ref(), PlanExpression::Column(_))
                && matches!(pair.right.as_ref(), PlanExpression::List(_)) =>
        {
            FilterKind::NegativeOnly
        }
        PlanExpression::Not(inner) => match classify_single_side_conjunct(inner) {
            FilterKind::Positive => FilterKind::NegativeOnly,
            FilterKind::NegativeOnly | FilterKind::Other => FilterKind::Other,
        },
        PlanExpression::Or(pair) => {
            if classify_single_side_conjunct(&pair.left) == FilterKind::Positive
                && classify_single_side_conjunct(&pair.right) == FilterKind::Positive
            {
                FilterKind::Positive
            } else {
                FilterKind::Other
            }
        }
        PlanExpression::And(pair) => {
            let lhs = classify_single_side_conjunct(&pair.left);
            let rhs = classify_single_side_conjunct(&pair.right);
            if lhs == FilterKind::Positive || rhs == FilterKind::Positive {
                FilterKind::Positive
            } else if lhs == FilterKind::NegativeOnly && rhs == FilterKind::NegativeOnly {
                FilterKind::NegativeOnly
            } else {
                FilterKind::Other
            }
        }
        PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::In(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_) => FilterKind::Other,
    }
}

/// Reports whether every top-level conjunct in `expr` is negative-only (broad/unselective).
pub(super) fn is_negative_only_filter(expr: &PlanExpression) -> Presence {
    let mut terms = Vec::new();
    flatten_and(expr, &mut terms);
    if !terms.is_empty()
        && terms
            .iter()
            .all(|term| classify_single_side_conjunct(term) == FilterKind::NegativeOnly)
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Map every [`ExpressionColumn`] inside `expr` using `mapper`.
pub(super) fn map_expr_cols<F>(expr: &PlanExpression, mapper: &F) -> PlanExpression
where
    F: Fn(&ExpressionColumn) -> ExpressionColumn,
{
    let recurse = |sub: &PlanExpression| map_expr_cols(sub, mapper);
    let map_pair = |pair: &ExpressionPair| ExpressionPair {
        left: Box::new(recurse(&pair.left)),
        right: Box::new(recurse(&pair.right)),
    };
    match expr {
        PlanExpression::Column(col) => PlanExpression::Column(mapper(col)),
        PlanExpression::Literal(_) | PlanExpression::Number(_) => expr.clone(),
        PlanExpression::Not(inner) => PlanExpression::Not(Box::new(recurse(inner))),
        PlanExpression::And(pair) => PlanExpression::And(map_pair(pair)),
        PlanExpression::Or(pair) => PlanExpression::Or(map_pair(pair)),
        PlanExpression::In(pair) => PlanExpression::In(map_pair(pair)),
        PlanExpression::NotIn(pair) => PlanExpression::NotIn(map_pair(pair)),
        PlanExpression::Compare(cmp) => PlanExpression::Compare(RowComparison {
            comparator: cmp.comparator,
            left: Box::new(recurse(&cmp.left)),
            right: Box::new(recurse(&cmp.right)),
        }),
        PlanExpression::List(items) => PlanExpression::List(items.iter().map(recurse).collect()),
        PlanExpression::Call(call) => PlanExpression::Call(FunctionCall {
            function: call.function,
            arguments: call.arguments.iter().map(recurse).collect(),
        }),
    }
}

/// Visit every [`ExpressionColumn`] in `expr`, returning `Presence::Present` iff `pred` holds for all.
pub(super) fn all_expr_cols<F>(expr: &PlanExpression, pred: &F) -> Presence
where
    F: Fn(&ExpressionColumn) -> Presence,
{
    let ok = match expr {
        PlanExpression::Column(col) => return pred(col),
        PlanExpression::Literal(_) | PlanExpression::Number(_) => true,
        PlanExpression::Not(inner) => all_expr_cols(inner, pred) == Presence::Present,
        PlanExpression::And(pair)
        | PlanExpression::Or(pair)
        | PlanExpression::In(pair)
        | PlanExpression::NotIn(pair) => {
            all_expr_cols(&pair.left, pred) == Presence::Present
                && all_expr_cols(&pair.right, pred) == Presence::Present
        }
        PlanExpression::Compare(cmp) => {
            all_expr_cols(&cmp.left, pred) == Presence::Present
                && all_expr_cols(&cmp.right, pred) == Presence::Present
        }
        PlanExpression::List(items) => items
            .iter()
            .all(|item| all_expr_cols(item, pred) == Presence::Present),
        PlanExpression::Call(call) => call
            .arguments
            .iter()
            .all(|arg| all_expr_cols(arg, pred) == Presence::Present),
    };
    if ok {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Reports whether a `Base` step is a strictly per-file catalog relation according to `steps.0.bases`.
pub(super) fn is_per_file_base(steps: &Steps, step: StepNumber) -> LocalityStatus {
    let idx = usize::from(step);
    let Some(OperatorCall::Base(_)) = steps.0.calls.get(idx) else {
        return LocalityStatus::NonLocal;
    };
    let Some(uses) = steps.0.bases.get(idx) else {
        return LocalityStatus::NonLocal;
    };
    if !uses.is_empty()
        && uses.iter().all(|base_use| {
            matches!(
                base_use,
                BaseUse::Catalog {
                    scope: RowScope::File,
                    ..
                }
            )
        })
    {
        LocalityStatus::PerFile
    } else {
        LocalityStatus::NonLocal
    }
}

/// Reports whether `root` transitively reads only per-file catalog relations and file-local operators.
pub(super) fn step_is_per_file(steps: &Steps, root: StepNumber) -> LocalityStatus {
    let total = steps.0.calls.len();
    let mut visited = vec![Presence::Absent; total];
    let mut stack = vec![root];
    while let Some(step) = stack.pop() {
        let idx = usize::from(step);
        let Some(mark) = visited.get_mut(idx) else {
            return LocalityStatus::NonLocal;
        };
        if *mark == Presence::Present {
            continue;
        }
        *mark = Presence::Present;
        let Some(call) = steps.0.calls.get(idx) else {
            return LocalityStatus::NonLocal;
        };
        match call {
            OperatorCall::Base(_) => {
                if is_per_file_base(steps, step) != LocalityStatus::PerFile {
                    return LocalityStatus::NonLocal;
                }
            }
            OperatorCall::Rows(_) => {}
            OperatorCall::SubtreeClass(_) => return LocalityStatus::NonLocal,
            OperatorCall::Antijoin(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::Axis(_)
            | OperatorCall::Capture(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Difference(_)
            | OperatorCall::Extend(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::Follow(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Intersection(_)
            | OperatorCall::Order(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Project(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::Select(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::Union(_)
            | OperatorCall::Words(_)
            | OperatorCall::Worklist(_) => {
                if let Some(ins) = steps.0.inputs.get(idx) {
                    stack.extend(ins.iter().copied());
                }
            }
        }
    }
    LocalityStatus::PerFile
}

/// Conservatively classify whether `step`'s downstream readers are all multiplicity-blind.
pub(super) fn step_multiplicity_safety(steps: &Steps, root: StepNumber) -> MultiplicitySafety {
    let total = steps.0.calls.len();
    let mut visited = vec![Presence::Absent; total];
    let mut stack = vec![root];
    while let Some(step) = stack.pop() {
        let idx = usize::from(step);
        let Some(mark) = visited.get_mut(idx) else {
            return MultiplicitySafety::Observing;
        };
        if *mark == Presence::Present {
            continue;
        }
        *mark = Presence::Present;
        if steps.0.emitted.get(idx) == Some(&Presence::Present) {
            return MultiplicitySafety::Observing;
        }
        let Some(readers) = steps.0.readers.get(idx) else {
            return MultiplicitySafety::Observing;
        };
        if readers.is_empty() {
            return MultiplicitySafety::Observing;
        }
        for &reader in readers {
            let reader_idx = usize::from(reader);
            let Some(call) = steps.0.calls.get(reader_idx) else {
                return MultiplicitySafety::Observing;
            };
            match call {
                OperatorCall::Antijoin(args) if args.right == step && args.left != step => {}
                OperatorCall::Union(_)
                | OperatorCall::Project(_)
                | OperatorCall::Difference(_)
                | OperatorCall::Intersection(_)
                | OperatorCall::GroupDigest(_) => {}
                OperatorCall::GroupCount(args)
                    if matches!(
                        &args.distinct,
                        CountedRows::Distinct(col) if !col.as_ref().is_empty()
                    ) => {}
                OperatorCall::Select(select) if select.count != CountMark::Counted => {
                    stack.push(reader);
                }
                OperatorCall::Antijoin(args) if args.left == step => {
                    stack.push(reader);
                }
                OperatorCall::Axis(args) if args.from == step => {
                    stack.push(reader);
                }
                OperatorCall::Extend(_)
                | OperatorCall::SpanBounds(_)
                | OperatorCall::SpanBetween(_)
                | OperatorCall::Replace(_)
                | OperatorCall::SourceMatches(_)
                | OperatorCall::Capture(_)
                | OperatorCall::RenderSyntax(_)
                | OperatorCall::FitsRendered(_)
                | OperatorCall::GroupMin(_)
                | OperatorCall::GroupMax(_) => {
                    stack.push(reader);
                }
                OperatorCall::Antijoin(_)
                | OperatorCall::AsOf(_)
                | OperatorCall::Axis(_)
                | OperatorCall::Base(_)
                | OperatorCall::Closure(_)
                | OperatorCall::Cycles(_)
                | OperatorCall::Follow(_)
                | OperatorCall::GroupCount(_)
                | OperatorCall::GroupOrdinal(_)
                | OperatorCall::Order(_)
                | OperatorCall::OrderedDfs(_)
                | OperatorCall::OrderedMatch(_)
                | OperatorCall::Prefixes(_)
                | OperatorCall::Rank(_)
                | OperatorCall::Rows(_)
                | OperatorCall::Select(_)
                | OperatorCall::SubtreeClass(_)
                | OperatorCall::Words(_)
                | OperatorCall::Worklist(_) => return MultiplicitySafety::Observing,
            }
        }
    }
    MultiplicitySafety::Blind
}

/// Reports whether `alias` is a written alias matching `expected`.
pub(super) fn alias_matches(actual: &SourceAlias, expected: &SourceAlias) -> Presence {
    if *expected != SourceAlias::Unwritten && actual == expected {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Update `steps.0.inputs[step_idx]` and `steps.0.readers` when replacing `old_inputs` with `new_inputs`.
pub(super) fn replace_step_inputs(
    steps: &mut Steps,
    step_idx: usize,
    old_inputs: &[StepNumber],
    new_inputs: Vec<StepNumber>,
) {
    let step_num = StepNumber::from(step_idx);
    for &old_src in old_inputs {
        if !new_inputs.contains(&old_src)
            && let Some(readers) = steps.0.readers.get_mut(usize::from(old_src))
        {
            readers.retain(|&reader| reader != step_num);
        }
    }
    for &new_src in &new_inputs {
        if let Some(readers) = steps.0.readers.get_mut(usize::from(new_src))
            && !readers.contains(&step_num)
        {
            readers.push(step_num);
        }
    }
    if let Some(slot) = steps.0.inputs.get_mut(step_idx) {
        *slot = new_inputs;
    }
}
