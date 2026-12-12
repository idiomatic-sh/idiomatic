//! Semijoin, count, and scalar predicate pushdown marking passes over select steps.

use crate::expansion::service::{calls, emitted, readers, replace};
use crate::expansion::types::Steps;
use crate::lower::constants::{PlanCount, PlanPoint};
use crate::passes::concepts::expressions::service::{conjuncts, step_inputs};
use crate::passes::concepts::expressions::types::MarkCount;
use crate::passes::concepts::reachability::service::{
    kept_source, multiplicity_view, probed_source,
};
use crate::passes::concepts::reachability::types::{
    JoinTestPolicy, MultiplicityView, ProbePatch, Worked,
};
use crate::passes::concepts::select_marks::types::{PushdownPatch, PushdownTotality};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::FxHashSet;
use ryo_operators::compare::service::expression;
use ryo_operators::operator_catalog::service::items as select_items;
use ryo_operators::{
    Comparator, CountMark, CountedRows, ExpressionColumn, ExpressionPair, OperatorCall,
    PlanConstant, PlanExpression, ProbeMark, RowComparison, RowCondition, SelectArguments,
    SelectedColumns, SourceAlias, StepInputs, StepNumber, UnionArguments,
};
use ryo_tree::Presence;

/// Flatten associative single-consumer `Union` chains into N-ary unions and deduplicate inputs.
pub(crate) fn flatten_unions(steps: &mut Steps) -> MarkCount {
    let total = calls(steps).len();
    let mut flattened = 0_usize;
    for place in 0..total {
        let step_number = StepNumber::from(place);
        let orig = {
            let Some(OperatorCall::Union(args)) = calls(steps).get(place) else {
                continue;
            };
            let mut list = Vec::with_capacity(2 + args.extra.len());
            list.push(args.left);
            list.push(args.right);
            list.extend_from_slice(&args.extra);
            list
        };
        let mut flat = Vec::with_capacity(orig.len());
        let mut seen = FxHashSet::default();
        let mut changed = false;
        for src in orig {
            let can_flatten = matches!(
                calls(steps).get(usize::from(src)),
                Some(OperatorCall::Union(_))
            ) && emitted(steps, src) == Presence::Absent
                && readers(steps, src) == [step_number];
            if can_flatten
                && let Some(OperatorCall::Union(child)) = calls(steps).get(usize::from(src))
            {
                changed = true;
                for grand in std::iter::once(child.left)
                    .chain(std::iter::once(child.right))
                    .chain(child.extra.iter().copied())
                {
                    if seen.insert(grand) {
                        flat.push(grand);
                    }
                }
            } else if seen.insert(src) {
                flat.push(src);
            } else {
                changed = true;
            }
        }
        if !changed {
            continue;
        }
        let (call, inputs) = match flat.as_slice() {
            [only] => (
                OperatorCall::Union(UnionArguments {
                    left: *only,
                    right: *only,
                    extra: Vec::new(),
                }),
                StepInputs(vec![*only, *only]),
            ),
            [first, second, rest @ ..] => (
                OperatorCall::Union(UnionArguments {
                    left: *first,
                    right: *second,
                    extra: rest.to_vec(),
                }),
                StepInputs(flat),
            ),
            [] => continue,
        };
        replace(steps, step_number, call, inputs);
        flattened += 1;
    }
    MarkCount(flattened)
}

impl From<MarkCount> for MeasurementCount {
    fn from(count: MarkCount) -> Self {
        Self {
            name: PlanCount::RowsOut.into(),
            value: u64::try_from(count.0).unwrap_or(u64::MAX).into(),
        }
    }
}

/// Select rewrites that preserve the multiplicity observed by downstream readers.
#[derive(Debug)]
pub(crate) struct SelectMarks<I> {
    /// Shared with the enclosing pass sequence.
    instruments: I,
}

impl<I: Instruments> SelectMarks<I> {
    /// Bind the recorder once for every pack handled by the planner.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Mark every eligible two-source select as a semijoin.
    pub(crate) fn mark_semijoins(&self, steps: &mut Steps) {
        let start = self.instruments.enter(PlanPoint::PassSemijoins.into());
        let all_calls = calls(steps);
        let mut memo = vec![Worked::Open; all_calls.len()];
        let patches: Vec<ProbePatch> = all_calls
            .iter()
            .enumerate()
            .filter_map(|(place, step)| {
                let OperatorCall::Select(select) = step else {
                    return None;
                };
                let step_number = StepNumber::from(place);
                let kept = kept_source(select, JoinTestPolicy::Required)?;
                if multiplicity_view(steps, &mut memo, step_number) != MultiplicityView::Blind {
                    return None;
                }
                Some(ProbePatch {
                    step: step_number,
                    probed: probed_source(kept),
                })
            })
            .collect();
        for patch in &patches {
            if let Some(OperatorCall::Select(select)) = calls(steps).get(usize::from(patch.step)) {
                let mut next = select.clone();
                next.probe = ProbeMark::Probed(patch.probed);
                let call = OperatorCall::Select(next);
                let next_inputs = step_inputs(steps, patch.step);
                replace(steps, patch.step, call, next_inputs);
            }
        }
        self.instruments
            .leave(start, &[MarkCount(patches.len()).into()]);
    }
}

/// Mark every eligible select feeding a non-distinct `group-count` as counted.
pub(crate) fn mark_counts(steps: &mut Steps) -> MarkCount {
    let all_calls = calls(steps);
    let patches: Vec<ProbePatch> = all_calls
        .iter()
        .enumerate()
        .filter_map(|(place, step)| {
            let OperatorCall::Select(select) = step else {
                return None;
            };
            let step_number = StepNumber::from(place);
            if emitted(steps, step_number) == Presence::Present {
                return None;
            }
            let [reader] = readers(steps, step_number) else {
                return None;
            };
            if let OperatorCall::GroupCount(count) = all_calls.get(usize::from(*reader))?
                && count.from == step_number
                && !matches!(
                    &count.distinct,
                    CountedRows::Distinct(column) if !column.as_ref().is_empty()
                )
            {
                let kept = kept_source(select, JoinTestPolicy::Optional)?;
                Some(ProbePatch {
                    step: step_number,
                    probed: probed_source(kept),
                })
            } else {
                None
            }
        })
        .collect();
    for patch in &patches {
        if let Some(OperatorCall::Select(select)) = calls(steps).get(usize::from(patch.step)) {
            let mut next = select.clone();
            next.probe = ProbeMark::Probed(patch.probed);
            next.count = CountMark::Counted;
            let call = OperatorCall::Select(next);
            let next_inputs = step_inputs(steps, patch.step);
            replace(steps, patch.step, call, next_inputs);
        }
    }
    MarkCount(patches.len())
}

/// Push a total scalar predicate from a sole consumer select into an inner equijoin.
pub(crate) fn mark_pushdowns(steps: &mut Steps) -> MarkCount {
    let all_calls = calls(steps);
    let patches: Vec<PushdownPatch> = (0..all_calls.len())
        .filter_map(|place| {
            let step_number = StepNumber::from(place);
            if emitted(steps, step_number) == Presence::Present {
                return None;
            }
            let [reader] = readers(steps, step_number) else {
                return None;
            };
            let (Some(OperatorCall::Select(join)), Some(OperatorCall::Select(filter))) =
                (all_calls.get(place), all_calls.get(usize::from(*reader)))
            else {
                return None;
            };
            let condition = necessary_pushdown(join, filter)?;
            Some(PushdownPatch {
                step: step_number,
                condition,
            })
        })
        .collect();
    for patch in &patches {
        if let Some(OperatorCall::Select(join)) = calls(steps).get(usize::from(patch.step)) {
            let mut next = join.clone();
            match next.probe {
                ProbeMark::Unmarked => {
                    next.probe = ProbeMark::Filtered(Box::new(patch.condition.clone()));
                }
                ProbeMark::Probed(_) => {
                    next.condition = match next.condition {
                        RowCondition::Every => RowCondition::Tested(patch.condition.clone().into()),
                        RowCondition::Tested(existing) => RowCondition::Tested(
                            PlanExpression::And(ExpressionPair {
                                left: Box::new(expression(&existing).clone()),
                                right: Box::new(patch.condition.clone()),
                            })
                            .into(),
                        ),
                    };
                }
                ProbeMark::Filtered(_) => continue,
            }
            let call = OperatorCall::Select(next);
            let next_inputs = step_inputs(steps, patch.step);
            replace(steps, patch.step, call, next_inputs);
        }
    }
    MarkCount(patches.len())
}

/// Resolve a consumer column reference back to its direct source column in `join`.
fn resolve_join_column<'a>(
    read: &ExpressionColumn,
    outer_alias: &SourceAlias,
    left_alias: &'a SourceAlias,
    right_alias: &'a SourceAlias,
    projected: &'a [ryo_operators::SelectItem],
) -> Option<&'a ExpressionColumn> {
    if read.alias != SourceAlias::Unwritten && read.alias != *outer_alias {
        return None;
    }
    let mut origins = projected.iter().filter(|item| item.name == read.column);
    let PlanExpression::Column(origin) = &origins.next()?.value else {
        return None;
    };
    if origins.next().is_some() || (origin.alias != *left_alias && origin.alias != *right_alias) {
        return None;
    }
    Some(origin)
}

/// Translate a consumer cross-source equality `a = b` into an equijoin key over `join`'s sides.
fn translate_cross_equality(
    conjunct: &PlanExpression,
    outer_alias: &SourceAlias,
    left_alias: &SourceAlias,
    right_alias: &SourceAlias,
    projected: &[ryo_operators::SelectItem],
) -> Option<PlanExpression> {
    let PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left,
        right,
    }) = conjunct
    else {
        return None;
    };
    let (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) =
        (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    let origin_l = resolve_join_column(lhs, outer_alias, left_alias, right_alias, projected)?;
    let origin_r = resolve_join_column(rhs, outer_alias, left_alias, right_alias, projected)?;
    if origin_l.alias == origin_r.alias {
        return None;
    }
    Some(PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(origin_l.clone())),
        right: Box::new(PlanExpression::Column(origin_r.clone())),
    }))
}

/// Extract total single-source filters and cross-source equijoin keys from `filter` across `join`.
fn necessary_pushdown(join: &SelectArguments, filter: &SelectArguments) -> Option<PlanExpression> {
    let [left, right] = join.sources.as_slice() else {
        return None;
    };
    let [outer] = filter.sources.as_slice() else {
        return None;
    };
    if matches!(join.probe, ProbeMark::Filtered(_)) || join.count != CountMark::Unmarked {
        return None;
    }
    let (SourceAlias::Written(_), SourceAlias::Written(_)) = (&left.alias, &right.alias) else {
        return None;
    };
    if left.alias == right.alias {
        return None;
    }
    let (RowCondition::Tested(test), SelectedColumns::Items(items)) =
        (&filter.condition, &join.columns)
    else {
        return None;
    };
    if let RowCondition::Tested(keys) = &join.condition
        && expression_totality(expression(keys)) != PushdownTotality::Total
    {
        return None;
    }
    let filter_expr = expression(test);
    if expression_totality(filter_expr) != PushdownTotality::Total {
        return None;
    }
    let projected = select_items(items);
    let mut pushed: Option<PlanExpression> = None;
    for conjunct in conjuncts(filter_expr) {
        let mut source_alias: Option<&SourceAlias> = None;
        let mut resolve = |read: &ExpressionColumn| {
            let origin =
                resolve_join_column(read, &outer.alias, &left.alias, &right.alias, projected)?;
            if source_alias.is_some_and(|alias| alias != &origin.alias) {
                return None;
            }
            source_alias = Some(&origin.alias);
            Some(PlanExpression::Column(origin.clone()))
        };
        let translated = translate_expression(conjunct, &mut resolve)
            .filter(|_| source_alias.is_some())
            .or_else(|| {
                translate_cross_equality(
                    conjunct,
                    &outer.alias,
                    &left.alias,
                    &right.alias,
                    projected,
                )
            });
        if let Some(rewritten) = translated {
            pushed = Some(match pushed {
                None => rewritten,
                Some(prev) => PlanExpression::And(ExpressionPair {
                    left: Box::new(prev),
                    right: Box::new(rewritten),
                }),
            });
        }
    }
    pushed
}

/// Classify whether `expr` is total (cannot fail with a runtime call or dynamic error).
fn expression_totality(expr: &PlanExpression) -> PushdownTotality {
    let total = match expr {
        PlanExpression::Column(_)
        | PlanExpression::Number(_)
        | PlanExpression::Literal(PlanConstant::Text(_) | PlanConstant::Absent) => true,
        PlanExpression::Compare(comparison) => {
            expression_totality(&comparison.left) == PushdownTotality::Total
                && expression_totality(&comparison.right) == PushdownTotality::Total
        }
        PlanExpression::In(pair)
        | PlanExpression::NotIn(pair)
        | PlanExpression::And(pair)
        | PlanExpression::Or(pair) => {
            expression_totality(&pair.left) == PushdownTotality::Total
                && expression_totality(&pair.right) == PushdownTotality::Total
        }
        PlanExpression::Not(inner) => expression_totality(inner) == PushdownTotality::Total,
        PlanExpression::List(items) => items
            .iter()
            .all(|item| expression_totality(item) == PushdownTotality::Total),
        PlanExpression::Call(_)
        | PlanExpression::Literal(
            PlanConstant::Number(_) | PlanConstant::List(_) | PlanConstant::Map(_),
        ) => false,
    };
    if total {
        PushdownTotality::Total
    } else {
        PushdownTotality::Fallible
    }
}

/// Rewrite every column reference in `expr` using `resolve`.
fn translate_expression(
    expr: &PlanExpression,
    resolve: &mut impl FnMut(&ExpressionColumn) -> Option<PlanExpression>,
) -> Option<PlanExpression> {
    let translate_pair = |pair: &ExpressionPair, resolver: &mut _| {
        Some(ExpressionPair {
            left: Box::new(translate_expression(&pair.left, resolver)?),
            right: Box::new(translate_expression(&pair.right, resolver)?),
        })
    };
    Some(match expr {
        PlanExpression::Column(read) => return resolve(read),
        PlanExpression::Number(_)
        | PlanExpression::Literal(PlanConstant::Text(_) | PlanConstant::Absent) => expr.clone(),
        PlanExpression::Compare(comparison) => PlanExpression::Compare(RowComparison {
            comparator: comparison.comparator,
            left: Box::new(translate_expression(&comparison.left, resolve)?),
            right: Box::new(translate_expression(&comparison.right, resolve)?),
        }),
        PlanExpression::In(pair) => PlanExpression::In(translate_pair(pair, resolve)?),
        PlanExpression::NotIn(pair) => PlanExpression::NotIn(translate_pair(pair, resolve)?),
        PlanExpression::And(pair) => PlanExpression::And(translate_pair(pair, resolve)?),
        PlanExpression::Or(pair) => PlanExpression::Or(translate_pair(pair, resolve)?),
        PlanExpression::Not(inner) => {
            PlanExpression::Not(Box::new(translate_expression(inner, resolve)?))
        }
        PlanExpression::List(items) => PlanExpression::List(
            items
                .iter()
                .map(|item| translate_expression(item, resolve))
                .collect::<Option<_>>()?,
        ),
        PlanExpression::Call(_)
        | PlanExpression::Literal(
            PlanConstant::Number(_) | PlanConstant::List(_) | PlanConstant::Map(_),
        ) => return None,
    })
}
