//! Downstream column-use reachability and axis exists-marking pass.
use crate::expansion::constants::{ARG_CHILD, ARG_ID};
use crate::expansion::service as expansion;
use crate::expansion::types::Steps;
use crate::passes::concepts::axis_marks::types::ColumnUse;
use crate::passes::concepts::expressions::service as expressions;
use crate::passes::concepts::expressions::types::{ColumnTarget, MarkCount, Mention, ReadAlias};
use crate::passes::concepts::reachability::service as reachability;
use crate::passes::concepts::reachability::types::{MultiplicityView, RowBehavior, Worked};
use crate::passes::constants::RELATED_COLUMN;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::service as operator_catalog;
use ryo_operators::{
    AxisArguments, Comparator, Direction, ExistsMark, OperatorCall, PlanConstant, PlanExpression,
    ProbeMark, RowComparison, RowCondition, SelectArguments, SelectedColumns, SourceAlias,
    StepInputs, StepNumber,
};
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::Presence;

/// Whether an axis domain step covers every child node of its edge relation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ChildDomainCoverage {
    /// Unfiltered projection of `child` as `id` from the edge relation.
    Universal,
    /// Filtered or unrelated domain step.
    Narrow,
}

/// Check whether `domain` is an unfiltered projection of `child` as `id` from `relation`.
fn is_universal_child_domain(
    steps: &Steps,
    relation: StepNumber,
    domain: StepNumber,
) -> ChildDomainCoverage {
    let Some(OperatorCall::Select(sel)) = expansion::calls(steps).get(usize::from(domain)) else {
        return ChildDomainCoverage::Narrow;
    };
    let [source] = sel.sources.as_slice() else {
        return ChildDomainCoverage::Narrow;
    };
    if source.step != relation
        || !matches!(sel.condition, RowCondition::Every)
        || !matches!(sel.probe, ProbeMark::Unmarked)
    {
        return ChildDomainCoverage::Narrow;
    }
    let SelectedColumns::Items(items) = &sel.columns else {
        return ChildDomainCoverage::Narrow;
    };
    if operator_catalog::items(items).iter().any(|item| {
        item.name.as_ref() == ARG_ID
            && matches!(
                &item.value,
                PlanExpression::Column(col) if col.column.as_ref() == ARG_CHILD
            )
    }) {
        ChildDomainCoverage::Universal
    } else {
        ChildDomainCoverage::Narrow
    }
}

/// Inspect an axis step's sole consumer chain to find an earlier selective `id: Node` domain.
fn find_narrow_axis_domain(
    steps: &Steps,
    all_calls: &[OperatorCall],
    axis_step: StepNumber,
    axis: &AxisArguments,
) -> Option<StepNumber> {
    if !matches!(
        axis.direction,
        Direction::Child | Direction::Descendant | Direction::Deep
    ) {
        return None;
    }
    if expansion::emitted(steps, axis_step) == Presence::Present
        || is_universal_child_domain(steps, axis.relation, axis.domain)
            != ChildDomainCoverage::Universal
    {
        return None;
    }
    let mut cur = axis_step;
    let mut rel_col = String::from(RELATED_COLUMN);
    if let [next] = expansion::readers(steps, cur)
        && expansion::emitted(steps, *next) == Presence::Absent
        && let Some(OperatorCall::Select(rename)) = all_calls.get(usize::from(*next))
        && rename.sources.len() == 1
        && matches!(rename.condition, RowCondition::Every)
        && let SelectedColumns::Items(items) = &rename.columns
        && let Some(mapped) = operator_catalog::items(items).iter().find(|item| {
            matches!(
                &item.value,
                PlanExpression::Column(col) if col.column.as_ref() == rel_col.as_str()
            )
        })
    {
        rel_col = mapped.name.as_ref().to_owned();
        cur = *next;
    }
    let [join_step] = expansion::readers(steps, cur) else {
        return None;
    };
    let OperatorCall::Select(join) = all_calls.get(usize::from(*join_step))? else {
        return None;
    };
    let [src0, src1] = join.sources.as_slice() else {
        return None;
    };
    let (cur_alias, other) = if src0.step == cur && src1.step != cur {
        (&src0.alias, src1)
    } else if src1.step == cur && src0.step != cur {
        (&src1.alias, src0)
    } else {
        return None;
    };
    if usize::from(other.step) >= usize::from(axis_step)
        || other.step == axis.domain
        || matches!(
            all_calls.get(usize::from(other.step)),
            Some(OperatorCall::Base(_))
        )
    {
        return None;
    }
    let other_has_node_id = expansion::shape(steps, other.step)
        .as_ref()
        .iter()
        .any(|col| col.name.as_ref() == ARG_ID && col.kind == CellKind::Node);
    if !other_has_node_id {
        return None;
    }
    let RowCondition::Tested(cond) = &join.condition else {
        return None;
    };
    let alias_matches = |written: &SourceAlias, expected: &SourceAlias| {
        *written != SourceAlias::Unwritten && written == expected
    };
    let joined_on_id = expressions::conjuncts(cond.as_ref())
        .into_iter()
        .any(|conj| {
            let PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left,
                right,
            }) = conj
            else {
                return false;
            };
            let (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) =
                (left.as_ref(), right.as_ref())
            else {
                return false;
            };
            (alias_matches(&lhs.alias, cur_alias)
                && lhs.column.as_ref() == rel_col.as_str()
                && alias_matches(&rhs.alias, &other.alias)
                && rhs.column.as_ref() == ARG_ID)
                || (alias_matches(&rhs.alias, cur_alias)
                    && rhs.column.as_ref() == rel_col.as_str()
                    && alias_matches(&lhs.alias, &other.alias)
                    && lhs.column.as_ref() == ARG_ID)
        });
    joined_on_id.then_some(other.step)
}

/// Narrow universal `axis(..., direction=child|descendant|deep, domain=tree_children)` steps
/// when their sole consumer joins `related` against an earlier selective `id: Node` table.
pub(crate) fn pushdown_axis_domains(steps: &mut Steps) -> MarkCount {
    let all_calls = expansion::calls(steps);
    let patches: Vec<(StepNumber, StepNumber)> = all_calls
        .iter()
        .enumerate()
        .filter_map(|(place, step)| {
            let OperatorCall::Axis(axis) = step else {
                return None;
            };
            let axis_step = StepNumber::from(place);
            find_narrow_axis_domain(steps, all_calls, axis_step, axis)
                .map(|new_domain| (axis_step, new_domain))
        })
        .collect();
    for &(axis_step, new_domain) in &patches {
        if let Some(OperatorCall::Axis(axis)) = expansion::calls(steps).get(usize::from(axis_step))
        {
            let mut next = *axis;
            next.domain = new_domain;
            let inputs = StepInputs(vec![next.from, next.relation, next.domain]);
            expansion::replace(steps, axis_step, OperatorCall::Axis(next), inputs);
        }
    }
    MarkCount(patches.len())
}

/// Reduce eligible axis traversals to existence tests.
#[derive(Debug)]
pub(crate) struct AxisMarks<I> {
    /// Shared with the pass sequence.
    instruments: I,
}
impl<I: Instruments> AxisMarks<I> {
    /// Bind the adapter once per planner.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Mark every eligible axis step whose `related` column is never read with `ExistsMark::Marked`.
    pub(crate) fn mark_axes(&self, steps: &mut Steps) -> MarkCount {
        let point = concat!(module_path!(), stringify!(::mark_axes)).into();
        self.instruments.measure(point, || {
            let all_calls = expansion::calls(steps);
            let mut blind_memo = vec![Worked::Open; all_calls.len()];
            let mut used_memo = vec![Worked::Open; all_calls.len()];
            let marks: Vec<StepNumber> = all_calls
                .iter()
                .enumerate()
                .filter_map(|(place, step)| {
                    let OperatorCall::Axis(axis) = step else {
                        return None;
                    };
                    let direction = axis.direction;
                    if !matches!(
                        direction,
                        Direction::Ancestor | Direction::Descendant | Direction::NearestAncestor
                    ) {
                        return None;
                    }
                    let step_number = StepNumber::from(place);
                    if column_use(
                        steps,
                        &mut used_memo,
                        step_number,
                        ColumnTarget(RELATED_COLUMN),
                    ) == ColumnUse::Used
                    {
                        return None;
                    }
                    let admitted =
                        reachability::multiplicity_view(steps, &mut blind_memo, step_number)
                            == MultiplicityView::Blind
                            || direction == Direction::NearestAncestor;
                    admitted.then_some(step_number)
                })
                .collect();
            for &step_number in &marks {
                if let Some(OperatorCall::Axis(axis)) =
                    expansion::calls(steps).get(usize::from(step_number))
                {
                    let mut next = *axis;
                    next.exists = ExistsMark::Marked;
                    let call = OperatorCall::Axis(next);
                    let next_inputs = expressions::step_inputs(steps, step_number);
                    expansion::replace(steps, step_number, call, next_inputs);
                }
            }
            MarkCount(marks.len())
        })
    }
}

/// Classify whether any consumer of `step` reads `column`.
pub(crate) fn column_use(
    steps: &Steps,
    memo: &mut [Worked],
    step: StepNumber,
    column: ColumnTarget<'_>,
) -> ColumnUse {
    if expansion::emitted(steps, step) == Presence::Present {
        return ColumnUse::Used;
    }
    let index = usize::from(step);
    match memo.get(index).copied() {
        Some(Worked::Holds) => return ColumnUse::Used,
        Some(Worked::Fails) => return ColumnUse::Unused,
        Some(Worked::Open) | None => {}
    }
    let all_calls = expansion::calls(steps);
    let mut use_state = ColumnUse::Unused;
    for &reader in expansion::readers(steps, step) {
        let Some(reading) = all_calls.get(usize::from(reader)) else {
            continue;
        };
        use_state = reader_reads_column(steps, memo, reading, step, reader, column);
        if use_state == ColumnUse::Used {
            break;
        }
    }
    if let Some(slot) = memo.get_mut(index) {
        *slot = match use_state {
            ColumnUse::Used => Worked::Holds,
            ColumnUse::Unused => Worked::Fails,
        };
    }
    use_state
}

/// Classify whether one consumer `reading` at `reader` reads `column` from `step`.
fn reader_reads_column(
    steps: &Steps,
    memo: &mut [Worked],
    reading: &OperatorCall,
    step: StepNumber,
    reader: StepNumber,
    column: ColumnTarget<'_>,
) -> ColumnUse {
    match reading {
        OperatorCall::Select(select) => selects_column(steps, memo, select, step, reader, column),
        OperatorCall::Antijoin(antijoin) => {
            let left_reads = antijoin.left == step
                && (antijoin.left_on.iter().any(|on| on.as_ref() == column.0)
                    || column_use(steps, memo, reader, column) == ColumnUse::Used);
            let right_reads = antijoin.right == step
                && antijoin.right_on.iter().any(|on| on.as_ref() == column.0);
            if left_reads || right_reads {
                ColumnUse::Used
            } else {
                ColumnUse::Unused
            }
        }
        OperatorCall::Axis(axis) if axis.from == step => {
            if expressions::mentions_column(reading, column) == Mention::Found
                || column.0 == ARG_ID
                || column_use(steps, memo, reader, column) == ColumnUse::Used
            {
                ColumnUse::Used
            } else {
                ColumnUse::Unused
            }
        }
        other @ (OperatorCall::Extend(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Capture(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::FitsRendered(_))
            if reachability::row_behavior(other) == RowBehavior::RowWise =>
        {
            if expressions::mentions_column(other, column) == Mention::Found
                || column_use(steps, memo, reader, column) == ColumnUse::Used
            {
                ColumnUse::Used
            } else {
                ColumnUse::Unused
            }
        }
        OperatorCall::GroupCount(_) | OperatorCall::GroupOrdinal(_) => {
            match expressions::mentions_column(reading, column) {
                Mention::Found => ColumnUse::Used,
                Mention::Absent => ColumnUse::Unused,
            }
        }
        OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Base(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Extend(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Project(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => ColumnUse::Used,
    }
}

/// Classify whether a select step reads `column` from its source `step`.
fn selects_column(
    steps: &Steps,
    memo: &mut [Worked],
    select: &SelectArguments,
    step: StepNumber,
    reader: StepNumber,
    column: ColumnTarget<'_>,
) -> ColumnUse {
    let aliases: Vec<ReadAlias> = select
        .sources
        .iter()
        .filter(|source| source.step == step)
        .map(|source| expressions::read_alias(&source.alias))
        .collect();
    let single = select.sources.len() == 1;
    let reads = |alias: &ReadAlias, name: &PlanConstant| {
        if matches!(name, PlanConstant::Text(text) if text.as_ref() == column.0)
            && (aliases.contains(alias) || (*alias == ReadAlias::Unaliased && single))
        {
            Mention::Found
        } else {
            Mention::Absent
        }
    };
    let in_condition = match &select.condition {
        RowCondition::Every => Mention::Absent,
        RowCondition::Tested(condition) => expressions::any_column(condition.as_ref(), &reads),
    };
    match &select.columns {
        SelectedColumns::All => {
            if in_condition == Mention::Found
                || column_use(steps, memo, reader, column) == ColumnUse::Used
            {
                ColumnUse::Used
            } else {
                ColumnUse::Unused
            }
        }
        SelectedColumns::Items(items) => {
            if in_condition == Mention::Found
                || operator_catalog::items(items)
                    .iter()
                    .any(|item| expressions::any_column(&item.value, &reads) == Mention::Found)
            {
                ColumnUse::Used
            } else {
                ColumnUse::Unused
            }
        }
    }
}
