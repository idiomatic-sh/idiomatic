//! Push `V`-only positive filters from `J = Select(V, Base)` into a selective `V_filtered` view.

use super::exprs::{
    alias_matches, all_expr_cols, classify_single_side_conjunct, expr_purity, flatten_and,
    fold_and, map_expr_cols, replace_step_inputs,
};
use super::reassociate_views::{ALIAS_LEFT, ALIAS_RIGHT};
use crate::expansion::types::{PlanRelation, Steps};
use crate::lower::concepts::unfold::types::{
    FilterKind, FilterPurity, ReassocView, ViewColumnOrigin, ViewSide,
};
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::{AliasName, ExpressionColumn, PlanExpression, SourceAlias};
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use ryo_operators::operator_catalog::types::{OperatorCall, SelectArguments};
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use ryo_tree::tree_read::types::Presence;

/// Planned rewrite replacing `J = Select(V, Base)` with `V_filtered` + `J' = Select(V_filtered, Base)`.
pub(super) struct ViewFilterPlan {
    /// Selective `Base_A ⋈ Base_B` step with `J`'s `V`-only positive conjuncts pushed down.
    filtered_call: SelectArguments,
    /// Input steps for `filtered_call`.
    filtered_inputs: Vec<StepNumber>,
    /// Output shape of `filtered_call`.
    filtered_shape: Shape,
    /// Rewritten `J'` reading `V_filtered` (placeholder `StepNumber(0)` at `view_slot`).
    outer_call: SelectArguments,
    /// Slot index (`0` or `1`) of the view inside `outer_call.sources`.
    view_slot: usize,
    /// Original partner `Base` step.
    partner_step: StepNumber,
}

/// Look up the [`CellKind`] of `col_name` in `shape`.
fn shape_cell_kind(shape: &Shape, col_name: &ColumnName) -> Option<CellKind> {
    shape
        .as_ref()
        .iter()
        .find(|field| field.name == *col_name)
        .map(|field| field.kind)
}

/// Collect all column names of `target_alias` mentioned inside `expr` in deterministic order.
fn collect_alias_columns(
    expr: &PlanExpression,
    target_alias: &SourceAlias,
    out: &mut Vec<ColumnName>,
) {
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            PlanExpression::Column(col) => {
                if col.alias == *target_alias && !out.contains(&col.column) {
                    out.push(col.column.clone());
                }
            }
            PlanExpression::Not(inner) => stack.push(inner),
            PlanExpression::And(pair)
            | PlanExpression::Or(pair)
            | PlanExpression::In(pair)
            | PlanExpression::NotIn(pair) => {
                stack.push(&pair.right);
                stack.push(&pair.left);
            }
            PlanExpression::Compare(cmp) => {
                stack.push(&cmp.right);
                stack.push(&cmp.left);
            }
            PlanExpression::List(items) => {
                for item in items.iter().rev() {
                    stack.push(item);
                }
            }
            PlanExpression::Call(call) => {
                for arg in call.arguments.iter().rev() {
                    stack.push(arg);
                }
            }
            PlanExpression::Literal(_) | PlanExpression::Number(_) => {}
        }
    }
}

/// Reports whether `expr` only references columns of `view_alias` (no partner columns).
fn is_view_only_conjunct(expr: &PlanExpression, view_alias: &SourceAlias) -> Presence {
    let only_view = all_expr_cols(expr, &|col| {
        if col.alias == *view_alias {
            Presence::Present
        } else {
            Presence::Absent
        }
    });
    let no_cols = all_expr_cols(expr, &|_| Presence::Absent);
    if only_view == Presence::Present && no_cols == Presence::Absent {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Build the filtered `Base_A ⋈ Base_B` projection items and shape for `needed_view_cols`.
fn build_filtered_view_projection(
    needed_view_cols: &[ColumnName],
    view: &ReassocView,
    relations: &[PlanRelation],
    alias_left: &SourceAlias,
    alias_right: &SourceAlias,
) -> Option<(Vec<SelectItem>, Shape)> {
    let left_shape = &relations.get(usize::from(view.left.rel_index))?.shape;
    let right_shape = &relations.get(usize::from(view.right.rel_index))?.shape;
    let mut items = Vec::with_capacity(needed_view_cols.len());
    let mut shape_cols = Vec::with_capacity(needed_view_cols.len());
    for col_name in needed_view_cols {
        let ViewColumnOrigin { side, column } = view.col_map.get(col_name)?;
        let (alias, kind) = match side {
            ViewSide::Left => (alias_left.clone(), shape_cell_kind(left_shape, column)?),
            ViewSide::Right => (alias_right.clone(), shape_cell_kind(right_shape, column)?),
        };
        shape_cols.push(ShapeColumn {
            name: col_name.clone(),
            kind,
        });
        items.push(SelectItem {
            name: col_name.clone(),
            value: PlanExpression::Column(ExpressionColumn {
                column: column.clone(),
                alias,
            }),
        });
    }
    Some((items, Shape::from(shape_cols)))
}

/// Ensure the filtered view retains the broad view's unique key column so multiplicity is exact.
fn ensure_view_unique_key(view: &ReassocView, needed_view_cols: &mut Vec<ColumnName>) {
    if !needed_view_cols.contains(&view.unique_key_output) {
        needed_view_cols.push(view.unique_key_output.clone());
    }
}

/// Validated `Select(V, Base)` pair eligible for pushing `V`-only positive filters into `V_filtered`.
struct ViewBaseMatch<'a> {
    /// Slot index (`0` or `1`) of `V` inside `select.sources`.
    view_slot: usize,
    /// Broad view source.
    view_src: &'a SelectSource,
    /// Partner `Base` source.
    partner_src: &'a SelectSource,
    /// Broad view metadata.
    view: &'a ReassocView,
    /// Outer join predicate expression.
    cond: &'a PlanExpression,
    /// Outer join projection items.
    items: &'a [SelectItem],
}

/// Match `select` as `Select(V, Base)` with pure resolvable expressions.
fn match_view_base_join<'a>(
    steps: &Steps,
    select: &'a SelectArguments,
    views: &'a FxHashMap<StepNumber, ReassocView>,
) -> Option<ViewBaseMatch<'a>> {
    if select.count != CountMark::Unmarked || matches!(select.probe, ProbeMark::Filtered(_)) {
        return None;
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
    let (view_slot, view_src, partner_src, view) = if let Some(view) = views.get(&src0.step)
        && matches!(
            steps.0.calls.get(usize::from(src1.step)),
            Some(OperatorCall::Base(_))
        ) {
        (0_usize, src0, src1, view)
    } else if let Some(view) = views.get(&src1.step)
        && matches!(
            steps.0.calls.get(usize::from(src0.step)),
            Some(OperatorCall::Base(_))
        )
    {
        (1_usize, src1, src0, view)
    } else {
        return None;
    };
    let check_col = |col: &ExpressionColumn| -> Presence {
        let valid = alias_matches(&col.alias, &partner_src.alias) == Presence::Present
            || (alias_matches(&col.alias, &view_src.alias) == Presence::Present
                && view.col_map.contains_key(&col.column));
        if valid {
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
    Some(ViewBaseMatch {
        view_slot,
        view_src,
        partner_src,
        view,
        cond: cond.as_ref(),
        items: shared_items.as_ref(),
    })
}

/// Plan pushing `V`-only positive filters from `J = Select(V, Base)` into a selective `V_filtered`.
pub(super) fn plan_view_filter_pushdown(
    steps: &Steps,
    relations: &[PlanRelation],
    select: &SelectArguments,
    views: &FxHashMap<StepNumber, ReassocView>,
) -> Option<ViewFilterPlan> {
    let matched = match_view_base_join(steps, select, views)?;
    let mut raw_terms = Vec::new();
    flatten_and(matched.cond, &mut raw_terms);
    let mut pushed_view_terms = Vec::new();
    let mut kept_outer_terms = Vec::new();
    let mut has_positive_push = Presence::Absent;
    for term in raw_terms {
        if is_view_only_conjunct(term, &matched.view_src.alias) == Presence::Present {
            if classify_single_side_conjunct(term) == FilterKind::Positive {
                has_positive_push = Presence::Present;
            }
            pushed_view_terms.push(term.clone());
        } else {
            kept_outer_terms.push(term.clone());
        }
    }
    if has_positive_push == Presence::Absent || kept_outer_terms.is_empty() {
        return None;
    }

    let alias_left = SourceAlias::Written(AliasName::from(ALIAS_LEFT.to_owned()));
    let alias_right = SourceAlias::Written(AliasName::from(ALIAS_RIGHT.to_owned()));
    let rewrite_view = |col: &ExpressionColumn| -> ExpressionColumn {
        if col.alias == matched.view_src.alias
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

    let mut filtered_terms = matched.view.view_conjuncts.clone();
    if let RowCondition::Tested(extra) = &matched.view.left.extra_condition {
        filtered_terms.push(map_expr_cols(extra.as_ref(), &|col| ExpressionColumn {
            column: col.column.clone(),
            alias: alias_left.clone(),
        }));
    }
    if let RowCondition::Tested(extra) = &matched.view.right.extra_condition {
        filtered_terms.push(map_expr_cols(extra.as_ref(), &|col| ExpressionColumn {
            column: col.column.clone(),
            alias: alias_right.clone(),
        }));
    }
    for pushed in pushed_view_terms {
        filtered_terms.push(map_expr_cols(&pushed, &rewrite_view));
    }
    let filtered_cond = fold_and(filtered_terms)?;
    let outer_cond = fold_and(kept_outer_terms)?;

    let mut needed_view_cols = Vec::new();
    collect_alias_columns(&outer_cond, &matched.view_src.alias, &mut needed_view_cols);
    for item in matched.items {
        collect_alias_columns(&item.value, &matched.view_src.alias, &mut needed_view_cols);
    }
    if needed_view_cols.is_empty() {
        return None;
    }
    ensure_view_unique_key(matched.view, &mut needed_view_cols);
    let (filtered_items, filtered_shape) = build_filtered_view_projection(
        &needed_view_cols,
        matched.view,
        relations,
        &alias_left,
        &alias_right,
    )?;

    let filtered_call = SelectArguments {
        sources: vec![
            SelectSource {
                step: matched.view.left.base_step,
                alias: alias_left,
            },
            SelectSource {
                step: matched.view.right.base_step,
                alias: alias_right,
            },
        ],
        columns: SelectedColumns::Items(filtered_items.into()),
        condition: RowCondition::Tested(filtered_cond.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let mut outer_call = select.clone();
    outer_call.condition = RowCondition::Tested(outer_cond.into());

    Some(ViewFilterPlan {
        filtered_call,
        filtered_inputs: vec![matched.view.left.base_step, matched.view.right.base_step],
        filtered_shape,
        outer_call,
        view_slot: matched.view_slot,
        partner_step: matched.partner_src.step,
    })
}

/// Append `plan.filtered_call` and rewrite `step_idx` in place to consume it.
pub(super) fn apply_view_filter_pushdown(
    steps: &mut Steps,
    step_idx: usize,
    mut plan: ViewFilterPlan,
) {
    let filtered_step = StepNumber::from(steps.0.calls.len());
    let outer_step = StepNumber::from(step_idx);
    steps.0.calls.push(OperatorCall::Select(plan.filtered_call));
    steps.0.shapes.push(plan.filtered_shape);
    steps.0.bases.push(Vec::new());
    steps.0.emitted.push(Presence::Absent);
    steps.0.readers.push(vec![outer_step]);
    for &src in &plan.filtered_inputs {
        if let Some(readers) = steps.0.readers.get_mut(usize::from(src))
            && !readers.contains(&filtered_step)
        {
            readers.push(filtered_step);
        }
    }
    steps.0.inputs.push(plan.filtered_inputs);

    if let Some(slot) = plan.outer_call.sources.get_mut(plan.view_slot) {
        slot.step = filtered_step;
    }
    let new_inputs = if plan.view_slot == 0_usize {
        vec![filtered_step, plan.partner_step]
    } else {
        vec![plan.partner_step, filtered_step]
    };
    let old_inputs = steps
        .0
        .inputs
        .get(step_idx)
        .map_or_else(Vec::new, Clone::clone);
    if let Some(slot) = steps.0.calls.get_mut(step_idx) {
        *slot = OperatorCall::Select(plan.outer_call);
    }
    replace_step_inputs(steps, step_idx, &old_inputs, new_inputs);
}
