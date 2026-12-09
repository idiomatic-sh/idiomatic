//! Downstream column-use reachability and axis exists-marking pass.

use crate::expansion::constants::ARG_ID;
use crate::expansion::service::{calls, emitted, readers, replace};
use crate::expansion::types::Steps;
use crate::passes::concepts::axis_marks::types::ColumnUse;
use crate::passes::concepts::expressions::service::{
    any_column, mentions_column, read_alias, step_inputs,
};
use crate::passes::concepts::expressions::types::{ColumnTarget, MarkCount, Mention, ReadAlias};
use crate::passes::concepts::reachability::service::{multiplicity_view, row_behavior};
use crate::passes::concepts::reachability::types::{MultiplicityView, RowBehavior, Worked};
use crate::passes::constants::RELATED_COLUMN;
use ryo_operators::compare::service::expression;
use ryo_operators::operator_catalog::service::items as select_items;
use ryo_operators::{
    Direction, ExistsMark, OperatorCall, PlanConstant, RowCondition, SelectArguments,
    SelectedColumns, StepNumber,
};
use ryo_tree::Presence;

/// Mark every eligible axis step whose `related` column is never read with `ExistsMark::Marked`.
pub(crate) fn mark_axes(steps: &mut Steps) -> MarkCount {
    let all_calls = calls(steps);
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
            let admitted = multiplicity_view(steps, &mut blind_memo, step_number)
                == MultiplicityView::Blind
                || direction == Direction::NearestAncestor;
            admitted.then_some(step_number)
        })
        .collect();
    for &step_number in &marks {
        if let Some(OperatorCall::Axis(axis)) = calls(steps).get(usize::from(step_number)) {
            let mut next = *axis;
            next.exists = ExistsMark::Marked;
            let call = OperatorCall::Axis(next);
            let next_inputs = step_inputs(steps, step_number);
            replace(steps, step_number, call, next_inputs);
        }
    }
    MarkCount(marks.len())
}

/// Classify whether any consumer of `step` reads `column`.
pub(crate) fn column_use(
    steps: &Steps,
    memo: &mut [Worked],
    step: StepNumber,
    column: ColumnTarget<'_>,
) -> ColumnUse {
    if emitted(steps, step) == Presence::Present {
        return ColumnUse::Used;
    }
    let index = usize::from(step);
    match memo.get(index).copied() {
        Some(Worked::Holds) => return ColumnUse::Used,
        Some(Worked::Fails) => return ColumnUse::Unused,
        Some(Worked::Open) | None => {}
    }
    let all_calls = calls(steps);
    let mut use_state = ColumnUse::Unused;
    for &reader in readers(steps, step) {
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
            if mentions_column(reading, column) == Mention::Found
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
            if row_behavior(other) == RowBehavior::RowWise =>
        {
            if mentions_column(other, column) == Mention::Found
                || column_use(steps, memo, reader, column) == ColumnUse::Used
            {
                ColumnUse::Used
            } else {
                ColumnUse::Unused
            }
        }
        OperatorCall::GroupCount(_) | OperatorCall::GroupOrdinal(_) => {
            match mentions_column(reading, column) {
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
        .map(|source| read_alias(&source.alias))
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
        RowCondition::Tested(condition) => any_column(expression(condition), &reads),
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
                || select_items(items)
                    .iter()
                    .any(|item| any_column(&item.value, &reads) == Mention::Found)
            {
                ColumnUse::Used
            } else {
                ColumnUse::Unused
            }
        }
    }
}
