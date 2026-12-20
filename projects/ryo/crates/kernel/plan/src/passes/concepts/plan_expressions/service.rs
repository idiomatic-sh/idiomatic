//! Expression and column-mention walks shared across marking passes.
use super::interface::PlanExpressionsServicePort;
use crate::arguments::constants::{
    DIR_ANCESTOR, DIR_CHILD, DIR_DEEP, DIR_DESCENDANT, DIR_NEAREST_ANCESTOR, DIR_NEXT_SIBLING,
    DIR_PARENT, DIR_PREVIOUS_SIBLING,
};
use crate::expansion::types::Emitted;
use crate::expansion::types::Readers;
use crate::expansion::types::StepReplacement;
use crate::expansion::types::Steps;
use crate::passes::concepts::plan_expressions::types::{
    ColumnTarget, MarkCount, Mention, PlanConjuncts, PushdownPatch, PushdownTotality, ReadAlias,
};
use crate::passes::constants::LEGACY_COL_TAG;
use crate::passes::constants::POINT_MARK_PUSHDOWNS;
use hashbrown::HashSet;
use instrumentation::Instruments;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::CountedRows;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::OptionalColumn;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operands::types::SharedItems;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::operator_catalog::types::SourceMatchesArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_tree::tree_read::types::Presence;

impl From<&SourceAlias> for ReadAlias {
    fn from(alias: &SourceAlias) -> Self {
        match alias {
            SourceAlias::Unwritten => ReadAlias::Unaliased,
            SourceAlias::Written(name) => ReadAlias::Named(name.clone()),
        }
    }
}

impl From<&PlanConstant> for ReadAlias {
    fn from(constant: &PlanConstant) -> Self {
        match constant {
            PlanConstant::Absent => ReadAlias::Unaliased,
            PlanConstant::Text(text) => ReadAlias::Named(AliasName::from(text.as_ref().to_owned())),
            other @ (PlanConstant::Number(_) | PlanConstant::List(_) | PlanConstant::Map(_)) => {
                ReadAlias::Other(other.clone())
            }
        }
    }
}

/// Accumulate either distinct names or a match for a single target as the expression is visited.
enum ColumnReads<'a> {
    /// All aliases mentioned, including legacy literal columns.
    Aliases(&'a mut HashSet<ReadAlias>),
    /// Match a column read in a selected input.
    Target {
        /// Names of the matching input in this step.
        aliases: &'a [ReadAlias],
        /// Column being traced.
        column: ColumnTarget<'a>,
        /// Whether unqualified reads refer to that input.
        unqualified: Presence,
        /// Current result for the enclosing expression.
        found: &'a mut Mention,
    },
}

/// Accumulate one column read into the active query.
fn observe(seen: &mut ColumnReads<'_>, alias: ReadAlias, name: Option<ColumnTarget<'_>>) {
    match seen {
        ColumnReads::Aliases(set) => {
            let _: bool = set.insert(alias);
        }
        ColumnReads::Target {
            aliases,
            column,
            unqualified,
            found,
        } => {
            if name == Some(*column)
                && (aliases.contains(&alias)
                    || (alias == ReadAlias::Unaliased && *unqualified == Presence::Present))
            {
                **found = Mention::Found;
            }
        }
    }
}
/// Walk every column read by `expr` using build 139's exact prototype walk.
fn columns_read(expr: &PlanExpression, seen: &mut ColumnReads<'_>) {
    match expr {
        PlanExpression::Column(read) => observe(
            seen,
            ReadAlias::from(&read.alias),
            Some(ColumnTarget(read.column.as_ref())),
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
fn constant_columns(constant: &PlanConstant, seen: &mut ColumnReads<'_>) {
    let PlanConstant::List(items) = constant else {
        return;
    };
    match items.first() {
        None => {}
        Some(PlanConstant::Text(head)) if head.as_ref() == LEGACY_COL_TAG => {
            if let (Some(name), Some(alias)) = (items.get(1), items.get(2)) {
                let text = if let PlanConstant::Text(text) = name {
                    Some(ColumnTarget(text.as_ref()))
                } else {
                    None
                };
                observe(seen, ReadAlias::from(alias), text);
            }
        }
        Some(_) => {
            for item in items.iter().skip(1) {
                constant_columns(item, seen);
            }
        }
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
/// Whether any text argument of a `source-matches` call equals `column`.
fn mentions_source_matches(matches: &SourceMatchesArguments, column: ColumnTarget<'_>) -> Mention {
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
/// Inspect expression reads and push total predicates across joins.
#[derive(Clone, Debug)]
pub(super) struct PlanExpressionsService<I> {
    /// The selected recorder.
    instruments: I,
}

impl<I: Instruments> PlanExpressionsService<I> {
    /// Bind the selected instruments and collaborators once for all packs.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
    /// Extract total single-source filters and cross-source equijoin keys from `filter` across `join`.
    fn necessary_pushdown(
        &self,
        join: &SelectArguments,
        filter: &SelectArguments,
    ) -> Option<PlanExpression> {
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
            && expression_totality(keys.as_ref()) != PushdownTotality::Total
        {
            return None;
        }
        let filter_expr = test.as_ref();
        if expression_totality(filter_expr) != PushdownTotality::Total {
            return None;
        }
        let projection = JoinProjection {
            outer: &outer.alias,
            left: &left.alias,
            right: &right.alias,
            columns: items,
        };
        let mut pushed: Option<PlanExpression> = None;
        for conjunct in self.conjuncts(filter_expr).0 {
            let mut source = None;
            let translated = translate_expression(conjunct, &projection, &mut source)
                .filter(|_| source.is_some())
                .or_else(|| translate_cross_equality(conjunct, &projection));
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
}

impl<I: Instruments> PlanExpressionsServicePort for PlanExpressionsService<I> {
    /// Return the recorded input step ordinals referenced by `step` inside `steps`.
    fn step_inputs(&self, steps: &Steps, step: StepNumber) -> StepInputs {
        StepInputs(
            steps
                .0
                .inputs
                .get(usize::from(step))
                .cloned()
                .unwrap_or_default(),
        )
    }
    /// Collect the distinct aliases read by `expr`.
    fn aliases_read(&self, expr: &PlanExpression) -> HashSet<ReadAlias> {
        let mut found = HashSet::new();
        columns_read(expr, &mut ColumnReads::Aliases(&mut found));
        found
    }
    /// Flatten an `and` tree into its left-to-right conjuncts.
    fn conjuncts<'e>(&self, expr: &'e PlanExpression) -> PlanConjuncts<'e> {
        match expr {
            PlanExpression::And(pair) => {
                let mut all = self.conjuncts(&pair.left);
                all.0.extend(self.conjuncts(&pair.right).0);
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
            | PlanExpression::Not(_)) => PlanConjuncts(vec![other]),
        }
    }
    /// Whether any text argument of `step` equals `column`.
    fn mentions_column(&self, step: &OperatorCall, column: ColumnTarget<'_>) -> Mention {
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
                        ryo_operators::operands::types::CaptureSeparator::Written(text)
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
    /// Push a total scalar predicate from a sole consumer select into an inner equijoin.
    fn mark_pushdowns(&self, steps: &mut Steps) -> MarkCount {
        let point = POINT_MARK_PUSHDOWNS.into();
        self.instruments.measure(point, || {
            let all_calls = &steps[..];
            let patches: Vec<PushdownPatch> = (0..all_calls.len())
                .filter_map(|place| {
                    let step_number = StepNumber::from(place);
                    if steps[Emitted(step_number)] == Presence::Present {
                        return None;
                    }
                    let [reader] = &steps[Readers(step_number)] else {
                        return None;
                    };
                    let (Some(OperatorCall::Select(join)), Some(OperatorCall::Select(filter))) =
                        (all_calls.get(place), all_calls.get(usize::from(*reader)))
                    else {
                        return None;
                    };
                    let condition = self.necessary_pushdown(join, filter)?;
                    Some(PushdownPatch {
                        step: step_number,
                        condition,
                    })
                })
                .collect();
            for patch in &patches {
                if let Some(OperatorCall::Select(join)) = steps[..].get(usize::from(patch.step)) {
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
                                        left: Box::new(existing.as_ref().clone()),
                                        right: Box::new(patch.condition.clone()),
                                    })
                                    .into(),
                                ),
                            };
                        }
                        ProbeMark::Filtered(_) => continue,
                    }
                    let call = OperatorCall::Select(next);
                    let next_inputs = self.step_inputs(steps, patch.step);
                    steps.0.extend([StepReplacement {
                        step: patch.step,
                        call,
                        inputs: next_inputs,
                    }]);
                }
            }
            MarkCount(patches.len())
        })
    }

    /// Check a column read against the source aliases of one reader.
    fn reads_column(
        &self,
        expr: &PlanExpression,
        column: ColumnTarget<'_>,
        aliases: &[ReadAlias],
        unqualified: Presence,
    ) -> Mention {
        let mut found = Mention::Absent;
        columns_read(
            expr,
            &mut ColumnReads::Target {
                aliases,
                column,
                unqualified,
                found: &mut found,
            },
        );
        found
    }
}
/// Borrow the projected join columns and aliases for one filter translation.
struct JoinProjection<'a> {
    /// Source name seen by the outer select.
    outer: &'a SourceAlias,
    /// Left join input.
    left: &'a SourceAlias,
    /// Right join input.
    right: &'a SourceAlias,
    /// Columns in the projection, preserving duplicates.
    columns: &'a SharedItems,
}
/// Resolve a reference with exactly one projected origin.
fn resolve_join_column<'a>(
    read: &ExpressionColumn,
    projection: &JoinProjection<'a>,
) -> Option<&'a ExpressionColumn> {
    if read.alias != SourceAlias::Unwritten && read.alias != *projection.outer {
        return None;
    }
    let mut origins = projection
        .columns
        .as_ref()
        .iter()
        .filter(|item| item.name == read.column);
    let PlanExpression::Column(origin) = &origins.next()?.value else {
        return None;
    };
    if origins.next().is_some()
        || (origin.alias != *projection.left && origin.alias != *projection.right)
    {
        return None;
    }
    Some(origin)
}

/// Translate a consumer cross-source equality `a = b` into an equijoin key over `join`'s sides.
fn translate_cross_equality(
    conjunct: &PlanExpression,
    projection: &JoinProjection<'_>,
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
    let origin_l = resolve_join_column(lhs, projection)?;
    let origin_r = resolve_join_column(rhs, projection)?;
    if origin_l.alias == origin_r.alias {
        return None;
    }
    Some(PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(origin_l.clone())),
        right: Box::new(PlanExpression::Column(origin_r.clone())),
    }))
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
/// Rewrite every column reference in `expr` through the join, refusing mixed sources.
fn translate_expression<'a>(
    expr: &PlanExpression,
    projection: &JoinProjection<'a>,
    source: &mut Option<&'a SourceAlias>,
) -> Option<PlanExpression> {
    let translate_pair = |pair: &ExpressionPair, seen: &mut _| {
        Some(ExpressionPair {
            left: Box::new(translate_expression(&pair.left, projection, seen)?),
            right: Box::new(translate_expression(&pair.right, projection, seen)?),
        })
    };
    Some(match expr {
        PlanExpression::Column(read) => {
            let origin = resolve_join_column(read, projection)?;
            if source.is_some_and(|alias| alias != &origin.alias) {
                return None;
            }
            *source = Some(&origin.alias);
            PlanExpression::Column(origin.clone())
        }
        PlanExpression::Number(_)
        | PlanExpression::Literal(PlanConstant::Text(_) | PlanConstant::Absent) => expr.clone(),
        PlanExpression::Compare(comparison) => PlanExpression::Compare(RowComparison {
            comparator: comparison.comparator,
            left: Box::new(translate_expression(&comparison.left, projection, source)?),
            right: Box::new(translate_expression(&comparison.right, projection, source)?),
        }),
        PlanExpression::In(pair) => PlanExpression::In(translate_pair(pair, source)?),
        PlanExpression::NotIn(pair) => PlanExpression::NotIn(translate_pair(pair, source)?),
        PlanExpression::And(pair) => PlanExpression::And(translate_pair(pair, source)?),
        PlanExpression::Or(pair) => PlanExpression::Or(translate_pair(pair, source)?),
        PlanExpression::Not(inner) => {
            PlanExpression::Not(Box::new(translate_expression(inner, projection, source)?))
        }
        PlanExpression::List(items) => PlanExpression::List(
            items
                .iter()
                .map(|item| translate_expression(item, projection, source))
                .collect::<Option<_>>()?,
        ),
        PlanExpression::Call(_)
        | PlanExpression::Literal(
            PlanConstant::Number(_) | PlanConstant::List(_) | PlanConstant::Map(_),
        ) => return None,
    })
}
