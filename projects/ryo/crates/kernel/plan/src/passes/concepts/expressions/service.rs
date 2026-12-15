//! Expression and column-mention walks shared across marking passes.

use crate::expansion::constants::{
    DIR_ANCESTOR, DIR_CHILD, DIR_DEEP, DIR_DESCENDANT, DIR_NEAREST_ANCESTOR, DIR_NEXT_SIBLING,
    DIR_PARENT, DIR_PREVIOUS_SIBLING,
};
use crate::expansion::service::{calls, emitted, readers, replace};
use crate::expansion::types::Steps;
use crate::passes::concepts::expressions::types::{
    ColumnTarget, MarkCount, Mention, PushdownPatch, PushdownTotality, ReadAlias,
};
use crate::passes::constants::LEGACY_COL_TAG;
use hashbrown::HashSet;
use instrumentation::Instruments;
use ryo_operators::compare::service::expression;
use ryo_operators::operator_catalog::service::items as select_items;
use ryo_operators::{
    AliasName, Comparator, CountMark, CountedRows, Direction, ExpressionColumn, ExpressionPair,
    OperatorCall, OptionalColumn, PlanConstant, PlanExpression, ProbeMark, RowComparison,
    RowCondition, SelectArguments, SelectedColumns, SourceAlias, StepInputs, StepNumber,
};
use ryo_tree::tree_read::types::Presence;

/// Return the recorded input step ordinals referenced by `step` inside `steps`.
pub(crate) fn step_inputs(steps: &Steps, step: StepNumber) -> StepInputs {
    StepInputs(
        steps
            .as_ref()
            .inputs
            .get(usize::from(step))
            .cloned()
            .unwrap_or_default(),
    )
}

/// Convert a plan source alias to a comparable [`ReadAlias`].
pub(crate) fn read_alias(alias: &SourceAlias) -> ReadAlias {
    match alias {
        SourceAlias::Unwritten => ReadAlias::Unaliased,
        SourceAlias::Written(name) => ReadAlias::Named(name.clone()),
    }
}

/// Convert a constant appearing in an alias slot to a [`ReadAlias`].
pub(crate) fn constant_alias(constant: &PlanConstant) -> ReadAlias {
    match constant {
        PlanConstant::Absent => ReadAlias::Unaliased,
        PlanConstant::Text(text) => ReadAlias::Named(AliasName::from(text.as_ref().to_owned())),
        other @ (PlanConstant::Number(_) | PlanConstant::List(_) | PlanConstant::Map(_)) => {
            ReadAlias::Other(other.clone())
        }
    }
}

/// Report whether any column read by `expr` satisfies `reads`.
pub(crate) fn any_column<F>(expr: &PlanExpression, reads: &F) -> Mention
where
    F: Fn(&ReadAlias, &PlanConstant) -> Mention,
{
    let mut found = Mention::Absent;
    columns_read(expr, &mut |alias, name| {
        if reads(alias, name) == Mention::Found {
            found = Mention::Found;
        }
    });
    found
}

/// Walk every column read by `expr` using build 139's exact prototype walk.
pub(crate) fn columns_read<F>(expr: &PlanExpression, seen: &mut F)
where
    F: FnMut(&ReadAlias, &PlanConstant),
{
    match expr {
        PlanExpression::Column(read) => seen(
            &read_alias(&read.alias),
            &PlanConstant::Text(read.column.as_ref().to_owned().into()),
        ),
        PlanExpression::Literal(constant) => constant_columns(constant, seen),
        PlanExpression::Number(_) => {}
        PlanExpression::List(items) => {
            for item in items {
                columns_read(item, seen);
            }
        }
        PlanExpression::Call(call) => {
            for argument in &call.arguments {
                columns_read(argument, seen);
            }
        }
        PlanExpression::Compare(comparison) => {
            columns_read(&comparison.left, seen);
            columns_read(&comparison.right, seen);
        }
        PlanExpression::In(pair)
        | PlanExpression::NotIn(pair)
        | PlanExpression::And(pair)
        | PlanExpression::Or(pair) => {
            columns_read(&pair.left, seen);
            columns_read(&pair.right, seen);
        }
        PlanExpression::Not(inner) => columns_read(inner, seen),
    }
}

/// Walk legacy `["col", name, alias]` constant lists.
fn constant_columns<F>(constant: &PlanConstant, seen: &mut F)
where
    F: FnMut(&ReadAlias, &PlanConstant),
{
    let PlanConstant::List(items) = constant else {
        return;
    };
    match items.first() {
        None => {}
        Some(PlanConstant::Text(head)) if head.as_ref() == LEGACY_COL_TAG => {
            if let (Some(name), Some(alias)) = (items.get(1), items.get(2)) {
                seen(&constant_alias(alias), name);
            }
        }
        Some(_) => {
            for item in items.iter().skip(1) {
                constant_columns(item, seen);
            }
        }
    }
}

/// Collect the distinct aliases read by `expr`.
pub(crate) fn aliases_read(expr: &PlanExpression) -> HashSet<ReadAlias> {
    let mut found = HashSet::new();
    columns_read(expr, &mut |alias, _| {
        let _: bool = found.insert(alias.clone());
    });
    found
}

/// Flatten an `and` tree into its left-to-right conjuncts.
pub(crate) fn conjuncts(expr: &PlanExpression) -> Vec<&PlanExpression> {
    match expr {
        PlanExpression::And(pair) => {
            let mut all = conjuncts(&pair.left);
            all.extend(conjuncts(&pair.right));
            all
        }
        other @ (PlanExpression::Column(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Number(_)
        | PlanExpression::List(_)
        | PlanExpression::Call(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Or(_)
        | PlanExpression::Not(_)) => vec![other],
    }
}

/// Return the canonical wire spelling of an axis direction.
const fn direction_name(direction: Direction) -> ColumnTarget<'static> {
    ColumnTarget(match direction {
        Direction::Parent => DIR_PARENT,
        Direction::Child => DIR_CHILD,
        Direction::Ancestor => DIR_ANCESTOR,
        Direction::Descendant => DIR_DESCENDANT,
        Direction::NearestAncestor => DIR_NEAREST_ANCESTOR,
        Direction::Deep => DIR_DEEP,
        Direction::PreviousSibling => DIR_PREVIOUS_SIBLING,
        Direction::NextSibling => DIR_NEXT_SIBLING,
    })
}

/// Whether any text argument of `step` equals `column`.
pub(crate) fn mentions_column(step: &OperatorCall, column: ColumnTarget<'_>) -> Mention {
    let matches_col = |candidate: ColumnTarget<'_>| candidate == column;
    let found = match step {
        OperatorCall::Extend(extend) => extend
            .values
            .iter()
            .any(|value| constant_mentions(&value.value, column) == Mention::Found),
        OperatorCall::SpanBetween(between) => [&between.start, &between.end, &between.output]
            .iter()
            .any(|name| matches_col(ColumnTarget(name.as_ref()))),
        OperatorCall::SpanBounds(bounds) => {
            [&bounds.span, &bounds.start_output, &bounds.end_output]
                .iter()
                .any(|name| matches_col(ColumnTarget(name.as_ref())))
        }
        OperatorCall::SourceMatches(matches) => {
            mentions_source_matches(matches, column) == Mention::Found
        }
        OperatorCall::Replace(replace_args) => {
            matches_col(ColumnTarget(replace_args.text.as_ref()))
                || matches_col(ColumnTarget(replace_args.pattern.as_ref()))
                || matches_col(ColumnTarget(replace_args.replacement.as_ref()))
                || matches_col(ColumnTarget(replace_args.output.as_ref()))
        }
        OperatorCall::Capture(capture) => {
            matches_col(ColumnTarget(capture.path.as_ref()))
                || matches_col(ColumnTarget(capture.pattern.as_ref()))
                || capture
                    .captures
                    .iter()
                    .any(|name| matches_col(ColumnTarget(name.as_ref())))
                || matches!(
                    &capture.separator,
                    ryo_operators::CaptureSeparator::Written(text)
                        if matches_col(ColumnTarget(text.as_ref()))
                )
        }
        OperatorCall::RenderSyntax(render) => {
            matches_col(ColumnTarget(render.node.as_ref()))
                || matches_col(ColumnTarget(render.context.as_ref()))
                || matches_col(ColumnTarget(render.output.as_ref()))
        }
        OperatorCall::FitsRendered(fits) => {
            fits.texts
                .iter()
                .any(|name| matches_col(ColumnTarget(name.as_ref())))
                || fits
                    .literals
                    .iter()
                    .any(|text| matches_col(ColumnTarget(text.as_ref())))
                || matches_col(ColumnTarget(fits.span.as_ref()))
        }
        OperatorCall::Axis(axis) => matches_col(direction_name(axis.direction)),
        OperatorCall::GroupCount(count) => {
            count
                .keys
                .iter()
                .any(|name| matches_col(ColumnTarget(name.as_ref())))
                || matches_col(ColumnTarget(count.count.as_ref()))
                || matches!(
                    &count.distinct,
                    CountedRows::Distinct(name) if matches_col(ColumnTarget(name.as_ref()))
                )
        }
        OperatorCall::GroupOrdinal(ordinal) => {
            ordinal
                .keys
                .iter()
                .any(|name| matches_col(ColumnTarget(name.as_ref())))
                || matches_col(ColumnTarget(ordinal.order.as_ref()))
                || matches_col(ColumnTarget(ordinal.output.as_ref()))
        }
        OperatorCall::Base(_)
        | OperatorCall::Select(_)
        | OperatorCall::Union(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Follow(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::Worklist(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::Order(_)
        | OperatorCall::Project(_)
        | OperatorCall::Rows(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Words(_)
        | OperatorCall::Rank(_) => false,
    };
    if found {
        Mention::Found
    } else {
        Mention::Absent
    }
}

/// Whether any text argument of a `source-matches` call equals `column`.
fn mentions_source_matches(
    matches: &ryo_operators::SourceMatchesArguments,
    column: ColumnTarget<'_>,
) -> Mention {
    let matches_col = |candidate: ColumnTarget<'_>| candidate == column;
    let optional = |written: &OptionalColumn| matches!(written, OptionalColumn::Written(name) if matches_col(ColumnTarget(name.as_ref())));
    let found = matches_col(ColumnTarget(matches.span.as_ref()))
        || matches_col(ColumnTarget(matches.pattern.as_ref()))
        || matches_col(ColumnTarget(matches.output.as_ref()))
        || [
            &matches.base_line,
            &matches.line_output,
            &matches.capture,
            &matches.capture_output,
            &matches.capture_text_output,
            &matches.capture_line_output,
        ]
        .into_iter()
        .any(optional)
        || matches
            .capture_texts
            .iter()
            .any(|text| matches_col(ColumnTarget(text.output.as_ref())));
    if found {
        Mention::Found
    } else {
        Mention::Absent
    }
}

/// Whether `constant` mentions `column` as a text literal in a list or map value.
fn constant_mentions(constant: &PlanConstant, column: ColumnTarget<'_>) -> Mention {
    let found = match constant {
        PlanConstant::Text(text) => text.as_ref() == column.0,
        PlanConstant::List(items) => items
            .iter()
            .any(|item| constant_mentions(item, column) == Mention::Found),
        PlanConstant::Map(entries) => entries
            .iter()
            .any(|entry| constant_mentions(&entry.value, column) == Mention::Found),
        PlanConstant::Number(_) | PlanConstant::Absent => false,
    };
    if found {
        Mention::Found
    } else {
        Mention::Absent
    }
}

/// Translate restrictions from a consumer into filters over the join's sources.
#[derive(Debug)]
pub(crate) struct FilterExpressions<I> {
    /// Shared with the marking service.
    instruments: I,
}

impl<I: Instruments> FilterExpressions<I> {
    /// Bind expression analysis to the injected instruments.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Push a total scalar predicate from a sole consumer select into an inner equijoin.
    pub(crate) fn mark_pushdowns(&self, steps: &mut Steps) -> MarkCount {
        let point = concat!(module_path!(), stringify!(::mark_pushdowns)).into();
        self.instruments.measure(point, || {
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
                if let Some(OperatorCall::Select(join)) = calls(steps).get(usize::from(patch.step))
                {
                    let mut next = join.clone();
                    match next.probe {
                        ProbeMark::Unmarked => {
                            next.probe = ProbeMark::Filtered(Box::new(patch.condition.clone()));
                        }
                        ProbeMark::Probed(_) => {
                            next.condition = match next.condition {
                                RowCondition::Every => {
                                    RowCondition::Tested(patch.condition.clone().into())
                                }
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
        })
    }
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
