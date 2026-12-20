//! Unfolding of 1-to-1 base projections into single-source selects and multi-source joins.

use super::exprs::{all_expr_cols, map_expr_cols, replace_step_inputs};
use super::op_unfold::unfold_non_select;
use crate::expansion::types::{PlanRelation, Steps};
use crate::lower::concepts::canonical::interface::ProjectionColumnsServicePort;
use crate::lower::concepts::unfold::types::BaseProj;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::{AliasName, ExpressionColumn, PlanExpression, SourceAlias};
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectedColumns,
};
use ryo_operators::operator_catalog::types::{OperatorCall, SelectArguments};
use ryo_operators::steps::types::StepNumber;
use ryo_tree::tree_read::types::Presence;

/// Unfold eligible 1-to-1 `BaseProj` steps into all supported consumer operators.
pub(super) fn unfold_consumers<N>(
    steps: &mut Steps,
    relations: &[PlanRelation],
    base_projs: &FxHashMap<StepNumber, BaseProj>,
    normalization: &N,
) where
    N: ProjectionColumnsServicePort,
{
    let total = steps.0.calls.len();
    for step_idx in 0..total {
        let Some(call) = steps.0.calls.get(step_idx).cloned() else {
            continue;
        };
        let old_inputs = steps
            .0
            .inputs
            .get(step_idx)
            .map_or_else(Vec::new, Clone::clone);
        let rewritten = if let OperatorCall::Select(select) = call {
            if select.sources.len() == 1_usize {
                unfold_single_select(&select, base_projs, normalization)
            } else if select.sources.len() >= 2_usize {
                unfold_multi_select(&select, relations, base_projs)
            } else {
                None
            }
        } else {
            unfold_non_select(call, base_projs)
        };
        if let Some((new_call, new_inputs)) = rewritten {
            if let Some(slot) = steps.0.calls.get_mut(step_idx) {
                *slot = new_call;
            }
            replace_step_inputs(steps, step_idx, &old_inputs, new_inputs);
        }
    }
}

/// Unfold a single-source `Select` reading a `BaseProj` directly onto its `Base`.
fn unfold_single_select<N>(
    select: &SelectArguments,
    base_projs: &FxHashMap<StepNumber, BaseProj>,
    normalization: &N,
) -> Option<(OperatorCall, Vec<StepNumber>)>
where
    N: ProjectionColumnsServicePort,
{
    if select.probe != ProbeMark::Unmarked || select.count != CountMark::Unmarked {
        return None;
    }
    let src = select.sources.first()?;
    let proj = base_projs.get(&src.step)?;
    let SelectedColumns::Items(shared) = &select.columns else {
        return None;
    };
    let items = shared.as_ref();
    if normalization.projected_columns(select, &proj.col_map) == Presence::Absent {
        return None;
    }
    let preserves_unique = proj.unique_key.as_str().is_some_and(|key_str| {
        items.iter().any(|item| {
            matches!(
                &item.value,
                PlanExpression::Column(col)
                    if proj
                        .col_map
                        .0
                        .get(&col.column)
                        .is_some_and(|base_col| base_col.as_ref() == key_str)
            )
        })
    });
    let multiplicity_safe = proj.full_width == Presence::Present
        || preserves_unique
        || items.len() < usize::from(proj.mid_width);
    if !multiplicity_safe {
        return None;
    }

    let new_items: Vec<SelectItem> = items
        .iter()
        .map(|item| SelectItem {
            name: item.name.clone(),
            value: normalization.rewrite_expr_columns(&item.value, &proj.col_map),
        })
        .collect();
    let new_condition = match &select.condition {
        RowCondition::Every => RowCondition::Every,
        RowCondition::Tested(cond) => RowCondition::Tested(
            normalization
                .rewrite_expr_columns(cond.as_ref(), &proj.col_map)
                .into(),
        ),
    };
    let mut updated = select.clone();
    if let Some(updated_src) = updated.sources.first_mut() {
        updated_src.step = proj.base_step;
    }
    updated.columns = SelectedColumns::Items(new_items.into());
    updated.condition = new_condition;
    Some((OperatorCall::Select(updated), vec![proj.base_step]))
}

/// Check that every column in `select` is valid to rewrite under `slot_maps` without literal capture.
fn multi_select_columns_safe(
    select: &SelectArguments,
    relations: &[PlanRelation],
    slot_maps: &FxHashMap<AliasName, &BaseProj>,
    unfolded_projs: &[&BaseProj],
) -> Presence {
    let check_col = |col: &ExpressionColumn| -> Presence {
        match &col.alias {
            SourceAlias::Written(alias_name) => {
                if let Some(proj) = slot_maps.get(alias_name) {
                    if proj.col_map.0.contains_key(&col.column) {
                        Presence::Present
                    } else {
                        Presence::Absent
                    }
                } else {
                    Presence::Present
                }
            }
            SourceAlias::Unwritten => {
                let collides = unfolded_projs.iter().any(|proj| {
                    proj.col_map.0.contains_key(&col.column)
                        || relations
                            .get(usize::from(proj.relation_index))
                            .is_some_and(|rel| {
                                rel.shape
                                    .as_ref()
                                    .iter()
                                    .any(|field| field.name == col.column)
                            })
                });
                if collides {
                    Presence::Absent
                } else {
                    Presence::Present
                }
            }
        }
    };
    let SelectedColumns::Items(shared) = &select.columns else {
        return Presence::Absent;
    };
    let items_ok = shared
        .as_ref()
        .iter()
        .all(|item| all_expr_cols(&item.value, &check_col) == Presence::Present);
    let cond_ok = match &select.condition {
        RowCondition::Every => true,
        RowCondition::Tested(cond) => all_expr_cols(cond.as_ref(), &check_col) == Presence::Present,
    };
    let probe_ok = match &select.probe {
        ProbeMark::Unmarked | ProbeMark::Probed(_) => true,
        ProbeMark::Filtered(expr) => all_expr_cols(expr, &check_col) == Presence::Present,
    };
    if items_ok && cond_ok && probe_ok {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Unfold any 1-to-1 `BaseProj` sources inside a multi-source `Select` join.
fn unfold_multi_select(
    select: &SelectArguments,
    relations: &[PlanRelation],
    base_projs: &FxHashMap<StepNumber, BaseProj>,
) -> Option<(OperatorCall, Vec<StepNumber>)> {
    let SelectedColumns::Items(shared) = &select.columns else {
        return None;
    };
    let mut seen_aliases: FxHashSet<&AliasName> = FxHashSet::default();
    let mut slot_maps: FxHashMap<AliasName, &BaseProj> = FxHashMap::default();
    let mut unfolded_projs: Vec<&BaseProj> = Vec::new();
    for src in &select.sources {
        let SourceAlias::Written(alias_name) = &src.alias else {
            return None;
        };
        if !seen_aliases.insert(alias_name) {
            return None;
        }
        if let Some(proj) = base_projs.get(&src.step) {
            let _prev = slot_maps.insert(alias_name.clone(), proj);
            unfolded_projs.push(proj);
        }
    }
    if unfolded_projs.is_empty() {
        return None;
    }
    if multi_select_columns_safe(select, relations, &slot_maps, &unfolded_projs) == Presence::Absent
    {
        return None;
    }

    let rewrite_col = |col: &ExpressionColumn| -> ExpressionColumn {
        if let SourceAlias::Written(alias_name) = &col.alias
            && let Some(proj) = slot_maps.get(alias_name)
            && let Some(base_col) = proj.col_map.0.get(&col.column)
        {
            return ExpressionColumn {
                column: base_col.clone(),
                alias: col.alias.clone(),
            };
        }
        col.clone()
    };
    let new_items: Vec<SelectItem> = shared
        .as_ref()
        .iter()
        .map(|item| SelectItem {
            name: item.name.clone(),
            value: map_expr_cols(&item.value, &rewrite_col),
        })
        .collect();
    let new_condition = match &select.condition {
        RowCondition::Every => RowCondition::Every,
        RowCondition::Tested(cond) => {
            RowCondition::Tested(map_expr_cols(cond.as_ref(), &rewrite_col).into())
        }
    };
    let new_probe = match &select.probe {
        ProbeMark::Unmarked => ProbeMark::Unmarked,
        ProbeMark::Probed(ord) => ProbeMark::Probed(*ord),
        ProbeMark::Filtered(expr) => {
            ProbeMark::Filtered(Box::new(map_expr_cols(expr, &rewrite_col)))
        }
    };
    let mut updated = select.clone();
    for src in &mut updated.sources {
        if let Some(proj) = base_projs.get(&src.step) {
            src.step = proj.base_step;
        }
    }
    updated.columns = SelectedColumns::Items(new_items.into());
    updated.condition = new_condition;
    updated.probe = new_probe;
    let new_inputs = updated.sources.iter().map(|src| src.step).collect();
    Some((OperatorCall::Select(updated), new_inputs))
}
