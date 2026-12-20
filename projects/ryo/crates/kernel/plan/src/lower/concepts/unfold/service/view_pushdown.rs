//! Predicate pushdown from single-source `Select` steps into broad two-source `Base ⋈ Base` views.

use super::exprs::{
    all_expr_cols, classify_single_side_conjunct, expr_purity, flatten_and, map_expr_cols,
    replace_step_inputs, step_multiplicity_safety,
};
use super::view_pushdown_collect::collect_base_join_views;
use crate::expansion::types::{PlanRelation, Steps};
use crate::lower::concepts::unfold::types::{
    BaseJoinView, FilterKind, FilterPurity, MultiplicitySafety, ViewSide,
};
use crate::lower::types::MergeKeys;
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::{
    ExpressionColumn, ExpressionPair, PlanExpression, SourceAlias,
};
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use ryo_operators::operator_catalog::types::{OperatorCall, SelectArguments};
use ryo_operators::steps::types::StepNumber;
use ryo_tree::tree_read::types::Presence;

/// Push selective single-source `Select` filters directly into broad `Base ⋈ Base` views.
pub(super) fn pushdown_into_base_joins(
    steps: &mut Steps,
    relations: &[PlanRelation],
    unique_keys: &MergeKeys,
) {
    let views = collect_base_join_views(steps, relations, unique_keys);
    if views.is_empty() {
        return;
    }
    let total = steps.0.calls.len();
    for step_idx in 0..total {
        let Some(OperatorCall::Select(select)) = steps.0.calls.get(step_idx).cloned() else {
            continue;
        };
        if let Some((updated, new_inputs)) = try_pushdown_consumer(steps, step_idx, &select, &views)
        {
            let old_inputs = steps
                .0
                .inputs
                .get(step_idx)
                .map_or_else(Vec::new, Clone::clone);
            if let Some(slot) = steps.0.calls.get_mut(step_idx) {
                *slot = OperatorCall::Select(updated);
            }
            replace_step_inputs(steps, step_idx, &old_inputs, new_inputs);
        }
    }
}

/// Reports whether `expr` adds a positive literal filter on `target_alias`'s `"kind"` column.
fn adds_positive_kind_filter(expr: &PlanExpression, target_alias: &SourceAlias) -> Presence {
    let mut terms = Vec::new();
    flatten_and(expr, &mut terms);
    let found = terms.iter().any(|term| {
        if classify_single_side_conjunct(term) != FilterKind::Positive {
            return false;
        }
        let mut has_target_kind = Presence::Absent;
        let mut stack = vec![*term];
        while let Some(node) = stack.pop() {
            match node {
                PlanExpression::Column(col) => {
                    if col.alias == *target_alias && col.column.as_ref() == "kind" {
                        has_target_kind = Presence::Present;
                    }
                }
                PlanExpression::Not(inner) => stack.push(inner),
                PlanExpression::And(pair)
                | PlanExpression::Or(pair)
                | PlanExpression::In(pair)
                | PlanExpression::NotIn(pair) => {
                    stack.push(&pair.left);
                    stack.push(&pair.right);
                }
                PlanExpression::Compare(cmp) => {
                    stack.push(&cmp.left);
                    stack.push(&cmp.right);
                }
                PlanExpression::List(items) => stack.extend(items),
                PlanExpression::Call(call) => stack.extend(&call.arguments),
                PlanExpression::Literal(_) | PlanExpression::Number(_) => {}
            }
        }
        has_target_kind == Presence::Present
    });
    if found {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Verify that fusing `step_idx` into `view` preserves exact row multiplicity.
fn consumer_pushdown_multiplicity_safe(
    steps: &Steps,
    step_idx: usize,
    items: &[SelectItem],
    view: &BaseJoinView,
) -> Presence {
    let consumer_keeps_key = items.iter().any(|item| {
        let PlanExpression::Column(col) = &item.value else {
            return false;
        };
        let Some(origin) = view.col_map.get(&col.column) else {
            return false;
        };
        (view.eq_on_right_key == Presence::Present
            && origin.side == ViewSide::Left
            && view.left_key.as_str() == Some(origin.column.as_ref()))
            || (view.eq_on_left_key == Presence::Present
                && origin.side == ViewSide::Right
                && view.right_key.as_str() == Some(origin.column.as_ref()))
    });
    if (view.preserves_unique_key == Presence::Present && consumer_keeps_key)
        || step_multiplicity_safety(steps, StepNumber::from(step_idx)) == MultiplicitySafety::Blind
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Attempt to fuse one single-source filtered `Select` into its upstream broad `BaseJoinView`.
fn try_pushdown_consumer(
    steps: &Steps,
    step_idx: usize,
    select: &SelectArguments,
    views: &FxHashMap<StepNumber, BaseJoinView>,
) -> Option<(SelectArguments, Vec<StepNumber>)> {
    if select.sources.len() != 1_usize
        || select.probe != ProbeMark::Unmarked
        || select.count != CountMark::Unmarked
    {
        return None;
    }
    let src = select.sources.first()?;
    let view = views.get(&src.step)?;
    let (RowCondition::Tested(cond), SelectedColumns::Items(shared_items)) =
        (&select.condition, &select.columns)
    else {
        return None;
    };
    if expr_purity(cond.as_ref()) != FilterPurity::Pure {
        return None;
    }
    let check_col = |col: &ExpressionColumn| -> Presence {
        let alias_ok = col.alias == SourceAlias::Unwritten || col.alias == src.alias;
        if alias_ok && view.col_map.contains_key(&col.column) {
            Presence::Present
        } else {
            Presence::Absent
        }
    };
    if all_expr_cols(cond.as_ref(), &check_col) == Presence::Absent
        || !shared_items
            .as_ref()
            .iter()
            .all(|item| all_expr_cols(&item.value, &check_col) == Presence::Present)
    {
        return None;
    }

    let rewrite_col = |col: &ExpressionColumn| -> ExpressionColumn {
        if let Some(origin) = view.col_map.get(&col.column) {
            let alias = match origin.side {
                ViewSide::Left => view.left_alias.clone(),
                ViewSide::Right => view.right_alias.clone(),
            };
            ExpressionColumn {
                column: origin.column.clone(),
                alias,
            }
        } else {
            col.clone()
        }
    };
    let rewritten_cond = map_expr_cols(cond.as_ref(), &rewrite_col);
    if view.has_any_positive_filter == Presence::Present {
        let adds_left_kind = view.left_unfiltered_kind == Presence::Present
            && adds_positive_kind_filter(&rewritten_cond, &view.left_alias) == Presence::Present;
        let adds_right_kind = view.right_unfiltered_kind == Presence::Present
            && adds_positive_kind_filter(&rewritten_cond, &view.right_alias) == Presence::Present;
        if !adds_left_kind && !adds_right_kind {
            return None;
        }
    }
    if consumer_pushdown_multiplicity_safe(steps, step_idx, shared_items.as_ref(), view)
        == Presence::Absent
    {
        return None;
    }

    let new_items: Vec<SelectItem> = shared_items
        .as_ref()
        .iter()
        .map(|item| SelectItem {
            name: item.name.clone(),
            value: map_expr_cols(&item.value, &rewrite_col),
        })
        .collect();
    let combined_cond = PlanExpression::And(ExpressionPair {
        left: Box::new(view.condition.clone()),
        right: Box::new(rewritten_cond),
    });
    let updated = SelectArguments {
        sources: vec![
            SelectSource {
                step: view.left_step,
                alias: view.left_alias.clone(),
            },
            SelectSource {
                step: view.right_step,
                alias: view.right_alias.clone(),
            },
        ],
        columns: SelectedColumns::Items(new_items.into()),
        condition: RowCondition::Tested(combined_cond.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    Some((updated, vec![view.left_step, view.right_step]))
}
