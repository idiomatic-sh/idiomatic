//! Join reassociation for `T ⋈ (Base1 ⋈ Base2)` and `T ⋈ (Base1 ⋈ WeakFilteredBase2)`.

use super::exprs::{
    alias_matches, all_expr_cols, expr_purity, flatten_and, map_expr_cols, replace_step_inputs,
    step_is_per_file, step_multiplicity_safety,
};
use super::reassociate_filter::{apply_view_filter_pushdown, plan_view_filter_pushdown};
use super::reassociate_plan::{
    FirstChoice, ReassocAliases, ReassocBases, ReassocPlan, assemble_reassoc_plan,
    split_reassoc_conjuncts,
};
use super::reassociate_views::{
    ALIAS_LEFT, ALIAS_RIGHT, collect_reassoc_views, is_native_probe_key,
};
use crate::expansion::types::{PlanRelation, Steps};
use crate::lower::concepts::unfold::types::{
    FilterPurity, LocalityStatus, MultiplicitySafety, ReassocView, ViewSide,
};
use crate::lower::types::MergeKeys;
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::{
    AliasName, Comparator, ExpressionColumn, PlanExpression, SourceAlias,
};
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use ryo_operators::operator_catalog::types::{OperatorCall, SelectArguments};
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::{ColumnName, Count};
use ryo_tree::tree_read::types::Presence;

/// Canonical alias for the selective driver `T` during reassociation.
const ALIAS_DRIVER: &str = "$t";

/// Reassociate joins between selective per-file drivers and broad `Base ⋈ Base` views.
pub(super) fn reassociate_base_joins(
    steps: &mut Steps,
    relations: &[PlanRelation],
    unique_keys: &MergeKeys,
) {
    let views = collect_reassoc_views(steps, relations, unique_keys);
    if views.is_empty() {
        return;
    }
    let original_len = steps.0.calls.len();
    for step_idx in 0..original_len {
        let Some(OperatorCall::Select(select)) = steps.0.calls.get(step_idx).cloned() else {
            continue;
        };
        if let Some(plan) = plan_reassociation(steps, step_idx, relations, &select, &views) {
            apply_reassociation(steps, step_idx, plan);
        } else if let Some(filter_plan) =
            plan_view_filter_pushdown(steps, relations, &select, &views)
        {
            apply_view_filter_pushdown(steps, step_idx, filter_plan);
        } else {
            // Neither reassociation nor view-filter pushdown applies.
        }
    }
}

/// Choose which side of `view` should join with `T` first so both steps drive `NativeKeyed` probes.
fn choose_first_side(
    j_terms: &[PlanExpression],
    view: &ReassocView,
    alias_driver: &SourceAlias,
    alias_left: &SourceAlias,
    alias_right: &SourceAlias,
) -> Option<FirstChoice> {
    let mut left_direct: Option<Count> = None;
    let mut right_direct: Option<Count> = None;
    let mut left_unique = Presence::Absent;
    let mut right_unique = Presence::Absent;
    let mut left_implied: Option<(ColumnName, Count)> = None;
    let mut right_implied: Option<(ColumnName, Count)> = None;

    for (idx, term) in j_terms.iter().enumerate() {
        let PlanExpression::Compare(cmp) = term else {
            continue;
        };
        if cmp.comparator != Comparator::Equal {
            continue;
        }
        let (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) =
            (cmp.left.as_ref(), cmp.right.as_ref())
        else {
            continue;
        };
        let (driver_col, view_col) = if lhs.alias == *alias_driver {
            (&lhs.column, rhs)
        } else if rhs.alias == *alias_driver {
            (&rhs.column, lhs)
        } else {
            continue;
        };
        if view_col.alias == *alias_left
            && is_native_probe_key(view_col.column.as_ref()) == Presence::Present
        {
            if left_direct.is_none() {
                left_direct = Some(Count::from(idx));
            }
            if view.left.unique_key.as_str() == Some(view_col.column.as_ref()) {
                left_unique = Presence::Present;
            }
            if view_col.column == view.bridge.left_col
                && is_native_probe_key(view.bridge.right_col.as_ref()) == Presence::Present
                && right_implied.is_none()
            {
                right_implied = Some((driver_col.clone(), Count::from(idx)));
            }
        } else if view_col.alias == *alias_right
            && is_native_probe_key(view_col.column.as_ref()) == Presence::Present
        {
            if right_direct.is_none() {
                right_direct = Some(Count::from(idx));
            }
            if view.right.unique_key.as_str() == Some(view_col.column.as_ref()) {
                right_unique = Presence::Present;
            }
            if view_col.column == view.bridge.right_col
                && is_native_probe_key(view.bridge.left_col.as_ref()) == Presence::Present
                && left_implied.is_none()
            {
                left_implied = Some((driver_col.clone(), Count::from(idx)));
            }
        } else {
            // Unrelated alias; ignore.
        }
    }

    if left_unique == Presence::Present && left_direct.is_some() {
        return Some(FirstChoice::Direct {
            side: ViewSide::Left,
        });
    }
    if right_unique == Presence::Present && right_direct.is_some() {
        return Some(FirstChoice::Direct {
            side: ViewSide::Right,
        });
    }
    if view.right.unique_key.as_str() == Some(view.bridge.right_col.as_ref())
        && let Some((driver_col, replaced_conjunct)) = right_implied
    {
        return Some(FirstChoice::Implied {
            side: ViewSide::Right,
            driver_col,
            first_col: view.bridge.right_col.clone(),
            replaced_conjunct,
        });
    }
    if view.left.unique_key.as_str() == Some(view.bridge.left_col.as_ref())
        && let Some((driver_col, replaced_conjunct)) = left_implied
    {
        return Some(FirstChoice::Implied {
            side: ViewSide::Left,
            driver_col,
            first_col: view.bridge.left_col.clone(),
            replaced_conjunct,
        });
    }
    if left_direct.is_some() {
        Some(FirstChoice::Direct {
            side: ViewSide::Left,
        })
    } else if right_direct.is_some() {
        Some(FirstChoice::Direct {
            side: ViewSide::Right,
        })
    } else {
        None
    }
}

/// Validated outer-join sources paired with their resolved broad view.
struct OuterJoinMatch<'a> {
    /// Selective per-file driver source.
    driver_src: &'a SelectSource,
    /// Broad view source.
    view_src: &'a SelectSource,
    /// Resolved broad view metadata.
    view: &'a ReassocView,
    /// Outer join predicate expression.
    cond: &'a PlanExpression,
    /// Outer join projection items.
    items: &'a [SelectItem],
}

/// Validate `select` as a pure, per-file two-source join between a selective driver and a broad view.
fn match_outer_join<'a>(
    steps: &Steps,
    step_idx: usize,
    select: &'a SelectArguments,
    views: &'a FxHashMap<StepNumber, ReassocView>,
) -> Option<OuterJoinMatch<'a>> {
    if select.count != CountMark::Unmarked {
        return None;
    }
    match &select.probe {
        ProbeMark::Unmarked => {}
        ProbeMark::Probed(_) => {
            if step_multiplicity_safety(steps, StepNumber::from(step_idx))
                != MultiplicitySafety::Blind
            {
                return None;
            }
        }
        ProbeMark::Filtered(_) => return None,
    }
    let [src0, src1] = select.sources.as_slice() else {
        return None;
    };
    if src0.alias == SourceAlias::Unwritten
        || src1.alias == SourceAlias::Unwritten
        || src0.alias == src1.alias
    {
        return None;
    }
    let (RowCondition::Tested(cond), SelectedColumns::Items(shared_items)) =
        (&select.condition, &select.columns)
    else {
        return None;
    };
    if expr_purity(cond.as_ref()) != FilterPurity::Pure {
        return None;
    }
    let (driver_src, view_src, view) = if let Some(view) = views.get(&src1.step)
        && !views.contains_key(&src0.step)
    {
        (src0, src1, view)
    } else if let Some(view) = views.get(&src0.step)
        && !views.contains_key(&src1.step)
    {
        (src1, src0, view)
    } else {
        return None;
    };
    if matches!(
        steps.0.calls.get(usize::from(driver_src.step)),
        Some(OperatorCall::Base(_))
    ) || step_is_per_file(steps, driver_src.step) != LocalityStatus::PerFile
    {
        return None;
    }
    let check_outer_col = |col: &ExpressionColumn| -> Presence {
        let valid = alias_matches(&col.alias, &driver_src.alias) == Presence::Present
            || (alias_matches(&col.alias, &view_src.alias) == Presence::Present
                && view.col_map.contains_key(&col.column));
        if valid {
            Presence::Present
        } else {
            Presence::Absent
        }
    };
    if all_expr_cols(cond.as_ref(), &check_outer_col) == Presence::Absent
        || !shared_items
            .as_ref()
            .iter()
            .all(|item| all_expr_cols(&item.value, &check_outer_col) == Presence::Present)
    {
        return None;
    }
    Some(OuterJoinMatch {
        driver_src,
        view_src,
        view,
        cond: cond.as_ref(),
        items: shared_items.as_ref(),
    })
}

/// Plan join reassociation for outer join `select` if it joins a per-file driver with a broad view.
fn plan_reassociation(
    steps: &Steps,
    step_idx: usize,
    relations: &[PlanRelation],
    select: &SelectArguments,
    views: &FxHashMap<StepNumber, ReassocView>,
) -> Option<ReassocPlan> {
    let matched = match_outer_join(steps, step_idx, select, views)?;
    let alias_driver = SourceAlias::Written(AliasName::from(ALIAS_DRIVER.to_owned()));
    let alias_left = SourceAlias::Written(AliasName::from(ALIAS_LEFT.to_owned()));
    let alias_right = SourceAlias::Written(AliasName::from(ALIAS_RIGHT.to_owned()));
    let rewrite_outer = |col: &ExpressionColumn| -> ExpressionColumn {
        if col.alias == matched.driver_src.alias {
            ExpressionColumn {
                column: col.column.clone(),
                alias: alias_driver.clone(),
            }
        } else if col.alias == matched.view_src.alias
            && let Some(origin) = matched.view.col_map.get(&col.column)
        {
            let alias = match origin.side {
                ViewSide::Left => alias_left.clone(),
                ViewSide::Right => alias_right.clone(),
            };
            ExpressionColumn {
                column: origin.column.clone(),
                alias,
            }
        } else {
            col.clone()
        }
    };
    let rewritten_j_cond = map_expr_cols(matched.cond, &rewrite_outer);
    let rewritten_items: Vec<SelectItem> = matched
        .items
        .iter()
        .map(|item| SelectItem {
            name: item.name.clone(),
            value: map_expr_cols(&item.value, &rewrite_outer),
        })
        .collect();
    let mut raw_j_terms = Vec::new();
    flatten_and(&rewritten_j_cond, &mut raw_j_terms);
    let j_terms: Vec<PlanExpression> = raw_j_terms.into_iter().cloned().collect();

    let choice = choose_first_side(
        &j_terms,
        matched.view,
        &alias_driver,
        &alias_left,
        &alias_right,
    )?;
    let first_side = match &choice {
        FirstChoice::Direct { side } | FirstChoice::Implied { side, .. } => *side,
    };
    let (first_base, second_base, alias_first, alias_second) = match first_side {
        ViewSide::Left => (
            &matched.view.left,
            &matched.view.right,
            alias_left,
            alias_right,
        ),
        ViewSide::Right => (
            &matched.view.right,
            &matched.view.left,
            alias_right,
            alias_left,
        ),
    };
    let aliases = ReassocAliases {
        driver: alias_driver,
        first: alias_first,
        second: alias_second,
    };
    let bases = ReassocBases {
        driver_step: matched.driver_src.step,
        driver_shape: steps.0.shapes.get(usize::from(matched.driver_src.step))?,
        first_base,
        first_shape: &relations.get(usize::from(first_base.rel_index))?.shape,
        second_base,
    };
    let split = split_reassoc_conjuncts(j_terms, matched.view, &choice, &aliases, &bases);
    assemble_reassoc_plan(&bases, aliases, split, rewritten_items)
}

/// Append `plan.mid_call` and rewrite `step_idx` in place to consume it.
fn apply_reassociation(steps: &mut Steps, step_idx: usize, mut plan: ReassocPlan) {
    let mid_step = StepNumber::from(steps.0.calls.len());
    let outer_step = StepNumber::from(step_idx);
    steps.0.calls.push(OperatorCall::Select(plan.mid_call));
    steps.0.shapes.push(plan.mid_shape);
    steps.0.bases.push(Vec::new());
    steps.0.emitted.push(Presence::Absent);
    steps.0.readers.push(vec![outer_step]);
    for &src in &plan.mid_inputs {
        if let Some(readers) = steps.0.readers.get_mut(usize::from(src))
            && !readers.contains(&mid_step)
        {
            readers.push(mid_step);
        }
    }
    steps.0.inputs.push(plan.mid_inputs);

    if let Some(first_src) = plan.outer_call.sources.first_mut() {
        first_src.step = mid_step;
    }
    let old_inputs = steps
        .0
        .inputs
        .get(step_idx)
        .map_or_else(Vec::new, Clone::clone);
    if let Some(slot) = steps.0.calls.get_mut(step_idx) {
        *slot = OperatorCall::Select(plan.outer_call);
    }
    replace_step_inputs(
        steps,
        step_idx,
        &old_inputs,
        vec![mid_step, plan.second_base_step],
    );
}
