//! Finalization of two-source base-join widening buckets into widened calls and reuse wrappers.

use super::pair_widen::{JoinSide, PairGroupBucket, PairProjectionSignature, PairWidenCandidate};
use crate::lower::concepts::cse::types::{
    PairWidenReuse, PairWidenStepAction, RuleStepKey, WidenGroupIndex, WidenPlan, WidenedGroupPlan,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::{
    ExpressionColumn, ExpressionPair, FunctionCall, PlanExpression, RowComparison, SourceAlias,
};
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use ryo_operators::operator_catalog::types::{OperatorCall, SelectArguments};
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;

/// Rewrite every column alias in `expr` from `(orig_left, orig_right)` to `(canon_left, canon_right)`.
pub(super) fn normalize_pair_expr(
    expr: &PlanExpression,
    orig_left: &SourceAlias,
    orig_right: &SourceAlias,
    canon_left: &SourceAlias,
    canon_right: &SourceAlias,
) -> Option<PlanExpression> {
    let recurse = |sub: &PlanExpression| {
        normalize_pair_expr(sub, orig_left, orig_right, canon_left, canon_right)
    };
    match expr {
        PlanExpression::Column(col) => {
            let alias = if col.alias == *orig_left {
                canon_left.clone()
            } else if col.alias == *orig_right {
                canon_right.clone()
            } else {
                return None;
            };
            Some(PlanExpression::Column(ExpressionColumn {
                column: col.column.clone(),
                alias,
            }))
        }
        PlanExpression::Literal(_) | PlanExpression::Number(_) => Some(expr.clone()),
        PlanExpression::Not(inner) => Some(PlanExpression::Not(Box::new(recurse(inner)?))),
        PlanExpression::And(pair) => Some(PlanExpression::And(ExpressionPair {
            left: Box::new(recurse(&pair.left)?),
            right: Box::new(recurse(&pair.right)?),
        })),
        PlanExpression::Or(pair) => Some(PlanExpression::Or(ExpressionPair {
            left: Box::new(recurse(&pair.left)?),
            right: Box::new(recurse(&pair.right)?),
        })),
        PlanExpression::In(pair) => Some(PlanExpression::In(ExpressionPair {
            left: Box::new(recurse(&pair.left)?),
            right: Box::new(recurse(&pair.right)?),
        })),
        PlanExpression::NotIn(pair) => Some(PlanExpression::NotIn(ExpressionPair {
            left: Box::new(recurse(&pair.left)?),
            right: Box::new(recurse(&pair.right)?),
        })),
        PlanExpression::Compare(cmp) => Some(PlanExpression::Compare(RowComparison {
            comparator: cmp.comparator,
            left: Box::new(recurse(&cmp.left)?),
            right: Box::new(recurse(&cmp.right)?),
        })),
        PlanExpression::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(recurse(item)?);
            }
            Some(PlanExpression::List(out))
        }
        PlanExpression::Call(call) => {
            let mut args = Vec::with_capacity(call.arguments.len());
            for arg in &call.arguments {
                args.push(recurse(arg)?);
            }
            Some(PlanExpression::Call(FunctionCall {
                function: call.function,
                arguments: args,
            }))
        }
    }
}

/// Build the widened projection list and column-name lookup table for one bucket.
fn build_pair_widened_items(
    ordered_union: &[(JoinSide, ColumnName)],
    eligible: &[PairWidenCandidate],
    canon_left: &SourceAlias,
    canon_right: &SourceAlias,
) -> (
    Vec<SelectItem>,
    FxHashMap<(JoinSide, ColumnName), ColumnName>,
) {
    let union_width = ordered_union.len();
    let full_width_template = eligible
        .iter()
        .find(|cand| cand.signature.0.len() == union_width);
    let mut widened_items: Vec<SelectItem> = Vec::with_capacity(union_width);
    let mut widened_name_map: FxHashMap<(JoinSide, ColumnName), ColumnName> = FxHashMap::default();
    if let Some(template) = full_width_template {
        for item in &template.signature.0 {
            let alias = match item.side {
                JoinSide::Left => canon_left.clone(),
                JoinSide::Right => canon_right.clone(),
            };
            let _prev =
                widened_name_map.insert((item.side, item.source.clone()), item.output.clone());
            widened_items.push(SelectItem {
                name: item.output.clone(),
                value: PlanExpression::Column(ExpressionColumn {
                    column: item.source.clone(),
                    alias,
                }),
            });
        }
    } else {
        let mut used_names: FxHashSet<ColumnName> = FxHashSet::default();
        for (side, col_name) in ordered_union {
            let alias = match side {
                JoinSide::Left => canon_left.clone(),
                JoinSide::Right => canon_right.clone(),
            };
            let out_name = if used_names.insert(col_name.clone()) {
                col_name.clone()
            } else {
                let prefix = match side {
                    JoinSide::Left => "$0:",
                    JoinSide::Right => "$1:",
                };
                let disambiguated = ColumnName::from(format!("{prefix}{}", col_name.as_ref()));
                let _ins = used_names.insert(disambiguated.clone());
                disambiguated
            };
            let _prev = widened_name_map.insert((*side, col_name.clone()), out_name.clone());
            widened_items.push(SelectItem {
                name: out_name,
                value: PlanExpression::Column(ExpressionColumn {
                    column: col_name.clone(),
                    alias,
                }),
            });
        }
    }
    (widened_items, widened_name_map)
}

/// Build the `PairWidenReuse` decision (`Direct` or wrapper `Select`) for one eligible candidate.
fn build_pair_reuse(
    cand: &PairWidenCandidate,
    widened_items: &[SelectItem],
    widened_name_map: &FxHashMap<(JoinSide, ColumnName), ColumnName>,
) -> Option<PairWidenReuse> {
    let exact_match = cand.signature.0.len() == widened_items.len()
        && cand
            .signature
            .0
            .iter()
            .zip(widened_items.iter())
            .all(|(item, wide)| {
                wide.name == item.output
                    && widened_name_map.get(&(item.side, item.source.clone())) == Some(&wide.name)
            });
    if exact_match {
        return Some(PairWidenReuse::Direct);
    }
    let wrapper_items: Vec<SelectItem> = cand
        .signature
        .0
        .iter()
        .filter_map(|item| {
            let wide_col = widened_name_map.get(&(item.side, item.source.clone()))?;
            Some(SelectItem {
                name: item.output.clone(),
                value: PlanExpression::Column(ExpressionColumn {
                    column: wide_col.clone(),
                    alias: SourceAlias::Unwritten,
                }),
            })
        })
        .collect();
    if wrapper_items.len() != cand.signature.0.len() {
        return None;
    }
    Some(PairWidenReuse::Project(Box::new(OperatorCall::Select(
        SelectArguments {
            sources: vec![SelectSource {
                step: StepNumber::from(0_usize),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::Items(wrapper_items.into()),
            condition: RowCondition::Every,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        },
    ))))
}

/// Finalize one candidate bucket into `widen_plan` when at least two distinct projections qualify.
fn finalize_one_pair_bucket(
    bucket: PairGroupBucket,
    canon_left: &SourceAlias,
    canon_right: &SourceAlias,
    widen_plan: &mut WidenPlan,
) {
    if bucket.distinct_signatures.len() < 2_usize {
        return;
    }
    let mut ordered_union: Vec<(JoinSide, ColumnName)> = Vec::new();
    for field in bucket.left_shape.as_ref() {
        if bucket
            .union_cols
            .contains(&(JoinSide::Left, field.name.clone()))
        {
            ordered_union.push((JoinSide::Left, field.name.clone()));
        }
    }
    for field in bucket.right_shape.as_ref() {
        if bucket
            .union_cols
            .contains(&(JoinSide::Right, field.name.clone()))
        {
            ordered_union.push((JoinSide::Right, field.name.clone()));
        }
    }
    let union_width = ordered_union.len();
    if union_width == 0_usize {
        return;
    }
    let eligible: Vec<PairWidenCandidate> = bucket
        .candidates
        .into_iter()
        .filter(|cand| {
            cand.signature.0.len() == union_width || cand.preserves_join_key == Presence::Present
        })
        .collect();
    let mut eligible_sigs: FxHashSet<&PairProjectionSignature> = FxHashSet::default();
    for cand in &eligible {
        let _ins = eligible_sigs.insert(&cand.signature);
    }
    if eligible_sigs.len() < 2_usize {
        return;
    }

    let (widened_items, widened_name_map) =
        build_pair_widened_items(&ordered_union, &eligible, canon_left, canon_right);
    let widened_call = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(0_usize),
                alias: canon_left.clone(),
            },
            SelectSource {
                step: StepNumber::from(1_usize),
                alias: canon_right.clone(),
            },
        ],
        columns: SelectedColumns::Items(widened_items.clone().into()),
        condition: bucket.key.condition,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let group_idx = WidenGroupIndex(widen_plan.pair_groups.len());
    widen_plan
        .pair_groups
        .push(WidenedGroupPlan { widened_call });

    for cand in eligible {
        let Some(reuse) = build_pair_reuse(&cand, &widened_items, &widened_name_map) else {
            continue;
        };
        let key = RuleStepKey {
            rule: cand.rule_index,
            step: cand.step_index,
        };
        let _prev = widen_plan.pair_actions.insert(
            key,
            PairWidenStepAction {
                group_index: group_idx,
                left_base_step: cand.left_base_step,
                right_base_step: cand.right_base_step,
                reuse,
            },
        );
    }
}

/// Build the widened two-source `Select` and per-candidate reuse actions for eligible buckets.
pub(super) fn finalize_pair_widen_groups(
    buckets: Vec<PairGroupBucket>,
    canon_left: &SourceAlias,
    canon_right: &SourceAlias,
    widen_plan: &mut WidenPlan,
) {
    for bucket in buckets {
        finalize_one_pair_bucket(bucket, canon_left, canon_right, widen_plan);
    }
}
