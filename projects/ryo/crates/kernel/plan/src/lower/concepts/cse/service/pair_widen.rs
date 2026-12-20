//! Cross-rule multi-query CSE: alias-independent projection-widening for two-source base joins.

use super::pair_widen_finalize::{finalize_pair_widen_groups, normalize_pair_expr};
use super::{expensive_tree_col_bucket, physical_tree_column};
use crate::lower::concepts::cse::types::{
    CostBucket, RuleIndex, TreeColumnInfo, WidenGroupIndex, WidenPlan, WidenedRuleMeta,
};
use crate::lower::concepts::projection_bases::types::{OwnedInput, ResolvedWorkerBase};
use crate::lower::constants::{TREE_EDGES_CHILD_KEY_ORDINAL, TREE_ID_KEY_ORDINAL};
use crate::lower::types::{Plan, PlannedRule, WorkerRule};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::{AliasName, Comparator, PlanExpression, SourceAlias};
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectedColumns, SharedItems,
};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;

/// Which side of a canonicalized two-source base join owns a projected column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum JoinSide {
    /// Left base (`$0`).
    Left,
    /// Right base (`$1`).
    Right,
}

/// One projected `(output_name, side, source_column)` item of a two-source base join.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct PairProjectedItem {
    /// Output column name emitted by the rule's `Select`.
    pub output: ColumnName,
    /// Which base side supplies the column.
    pub side: JoinSide,
    /// Column name on that base side.
    pub source: ColumnName,
}

/// Ordered projection signature distinguishing two-source joins over the same bases and predicate.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct PairProjectionSignature(pub Vec<PairProjectedItem>);

/// Grouping key identifying two-source base joins eligible for alias-independent widening CSE.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct PairWidenGroupKey {
    /// Left base relation input (`OwnedInput::Tree` or `OwnedInput::Catalog`).
    pub left_base: OwnedInput,
    /// Right base relation input (`OwnedInput::Tree` or `OwnedInput::Catalog`).
    pub right_base: OwnedInput,
    /// Canonicalized (`$0`, `$1`) join condition (`Every` or `Tested`).
    pub condition: RowCondition,
    /// Cost-isolation bucket for left base columns.
    pub left_cost: CostBucket,
    /// Cost-isolation bucket for right base columns.
    pub right_cost: CostBucket,
}

/// One candidate two-source base join discovered during pre-merge analysis.
pub(super) struct PairWidenCandidate {
    /// Rule index in the `rules` slice passed to `build_logical_plan`.
    pub rule_index: RuleIndex,
    /// Local step number of the `Select` inside that rule's `PlannedRule.steps`.
    pub step_index: StepNumber,
    /// Local step index of the left `Base` source step.
    pub left_base_step: StepNumber,
    /// Local step index of the right `Base` source step.
    pub right_base_step: StepNumber,
    /// Whether this candidate preserves a guaranteed unique key of the join.
    pub preserves_join_key: Presence,
    /// Ordered projection signature.
    pub signature: PairProjectionSignature,
}

/// Accumulated candidates sharing one [`PairWidenGroupKey`].
pub(super) struct PairGroupBucket {
    /// Grouping key.
    pub key: PairWidenGroupKey,
    /// Admitted shape of the left base.
    pub left_shape: Shape,
    /// Admitted shape of the right base.
    pub right_shape: Shape,
    /// Distinct authored projection signatures observed in this group.
    pub distinct_signatures: FxHashSet<PairProjectionSignature>,
    /// Union of `(JoinSide, ColumnName)` requested across all candidates.
    pub union_cols: FxHashSet<(JoinSide, ColumnName)>,
    /// All candidate steps assigned to this group.
    pub candidates: Vec<PairWidenCandidate>,
}

/// Collect and finalize two-source base-join widening groups into `plan`.
pub(super) fn populate_pair_widen_plan(
    plan: &Plan,
    rules: &[WorkerRule],
    rule_metas: &[WidenedRuleMeta],
    widen_plan: &mut WidenPlan,
) {
    let mut buckets: Vec<PairGroupBucket> = Vec::new();
    let mut group_index: FxHashMap<PairWidenGroupKey, WidenGroupIndex> = FxHashMap::default();
    let canon_left = SourceAlias::Written(AliasName::from("$0".to_owned()));
    let canon_right = SourceAlias::Written(AliasName::from("$1".to_owned()));

    for (rule_pos, worker_rule) in rules.iter().enumerate() {
        let Some(meta) = rule_metas.get(rule_pos) else {
            continue;
        };
        let Some(&plan_idx) = plan.indices.get(&worker_rule.rule) else {
            continue;
        };
        let Some(planned) = plan.rules.get(usize::from(plan_idx)) else {
            continue;
        };
        collect_rule_pair_candidates(
            RuleIndex(rule_pos),
            planned,
            meta,
            &canon_left,
            &canon_right,
            &mut buckets,
            &mut group_index,
        );
    }

    finalize_pair_widen_groups(buckets, &canon_left, &canon_right, widen_plan);
}

/// Reports whether `col_name` is the unique key column of `TreeForm::Elements | Edges | Places`.
fn is_tree_unique_key(base: &OwnedInput, base_shape: &Shape, col_name: &ColumnName) -> Presence {
    let matched = matches!(
        physical_tree_column(base, base_shape, col_name),
        Some(TreeColumnInfo {
            form: TreeForm::Elements | TreeForm::Places,
            physical,
        }) if u32::from(physical) == TREE_ID_KEY_ORDINAL
    ) || matches!(
        physical_tree_column(base, base_shape, col_name),
        Some(TreeColumnInfo {
            form: TreeForm::Edges,
            physical,
        }) if u32::from(physical) == TREE_EDGES_CHILD_KEY_ORDINAL
    );
    if matched {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Verify all column references in `expr` exist in `left_shape` or `right_shape` and collect cost buckets.
fn pair_expr_costs(
    expr: &PlanExpression,
    canon_left: &SourceAlias,
    canon_right: &SourceAlias,
    left_base: &ResolvedWorkerBase,
    right_base: &ResolvedWorkerBase,
) -> Option<(CostBucket, CostBucket)> {
    let mut left_bits = 0_u8;
    let mut right_bits = 0_u8;
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            PlanExpression::Column(col) => {
                if col.alias == *canon_left {
                    if !left_base
                        .shape
                        .as_ref()
                        .iter()
                        .any(|field| field.name == col.column)
                    {
                        return None;
                    }
                    if let Some(info) =
                        physical_tree_column(&left_base.owned, &left_base.shape, &col.column)
                    {
                        left_bits |= expensive_tree_col_bucket(info).0;
                    }
                } else if col.alias == *canon_right {
                    if !right_base
                        .shape
                        .as_ref()
                        .iter()
                        .any(|field| field.name == col.column)
                    {
                        return None;
                    }
                    if let Some(info) =
                        physical_tree_column(&right_base.owned, &right_base.shape, &col.column)
                    {
                        right_bits |= expensive_tree_col_bucket(info).0;
                    }
                } else {
                    return None;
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
    Some((CostBucket(left_bits), CostBucket(right_bits)))
}

/// Check whether a canonicalized two-source join preserves a guaranteed per-file unique key.
fn pair_preserves_join_key(
    condition: &RowCondition,
    canon_left: &SourceAlias,
    canon_right: &SourceAlias,
    left_base: &ResolvedWorkerBase,
    right_base: &ResolvedWorkerBase,
    items: &[PairProjectedItem],
) -> Presence {
    let RowCondition::Tested(cond) = condition else {
        return Presence::Absent;
    };
    let mut eq_on_left_key = Presence::Absent;
    let mut eq_on_right_key = Presence::Absent;
    let mut stack = vec![cond.as_ref()];
    while let Some(node) = stack.pop() {
        match node {
            PlanExpression::And(pair) => {
                stack.push(&pair.left);
                stack.push(&pair.right);
            }
            PlanExpression::Compare(cmp) if cmp.comparator == Comparator::Equal => {
                if let (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) =
                    (cmp.left.as_ref(), cmp.right.as_ref())
                {
                    let pair = if lhs.alias == *canon_left && rhs.alias == *canon_right {
                        Some((&lhs.column, &rhs.column))
                    } else if rhs.alias == *canon_left && lhs.alias == *canon_right {
                        Some((&rhs.column, &lhs.column))
                    } else {
                        None
                    };
                    if let Some((left_col, right_col)) = pair {
                        if is_tree_unique_key(&left_base.owned, &left_base.shape, left_col)
                            == Presence::Present
                        {
                            eq_on_left_key = Presence::Present;
                        }
                        if is_tree_unique_key(&right_base.owned, &right_base.shape, right_col)
                            == Presence::Present
                        {
                            eq_on_right_key = Presence::Present;
                        }
                    }
                }
            }
            PlanExpression::Call(_)
            | PlanExpression::Column(_)
            | PlanExpression::Compare(_)
            | PlanExpression::In(_)
            | PlanExpression::List(_)
            | PlanExpression::Literal(_)
            | PlanExpression::Not(_)
            | PlanExpression::NotIn(_)
            | PlanExpression::Number(_)
            | PlanExpression::Or(_) => {}
        }
    }
    let keeps_left_key = items.iter().any(|item| {
        item.side == JoinSide::Left
            && is_tree_unique_key(&left_base.owned, &left_base.shape, &item.source)
                == Presence::Present
    });
    let keeps_right_key = items.iter().any(|item| {
        item.side == JoinSide::Right
            && is_tree_unique_key(&right_base.owned, &right_base.shape, &item.source)
                == Presence::Present
    });
    if (eq_on_right_key == Presence::Present && keeps_left_key)
        || (eq_on_left_key == Presence::Present && keeps_right_key)
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Extract distinct projected `(output, side, source)` items for a two-source base join.
fn extract_pair_projection(
    shared_items: &SharedItems,
    orig_left: &SourceAlias,
    orig_right: &SourceAlias,
    left_base: &ResolvedWorkerBase,
    right_base: &ResolvedWorkerBase,
) -> Option<(PairProjectionSignature, CostBucket, CostBucket)> {
    let items = shared_items.as_ref();
    if items.is_empty() {
        return None;
    }
    let mut pairs = Vec::with_capacity(items.len());
    let mut seen_src: FxHashSet<(JoinSide, ColumnName)> = FxHashSet::default();
    let mut seen_out: FxHashSet<ColumnName> = FxHashSet::default();
    let mut left_bits = 0_u8;
    let mut right_bits = 0_u8;
    for item in items {
        let PlanExpression::Column(col) = &item.value else {
            return None;
        };
        let (side, base) = if col.alias == *orig_left {
            (JoinSide::Left, left_base)
        } else if col.alias == *orig_right {
            (JoinSide::Right, right_base)
        } else {
            return None;
        };
        if !base
            .shape
            .as_ref()
            .iter()
            .any(|field| field.name == col.column)
        {
            return None;
        }
        if !seen_src.insert((side, col.column.clone())) || !seen_out.insert(item.name.clone()) {
            return None;
        }
        if let Some(info) = physical_tree_column(&base.owned, &base.shape, &col.column) {
            let bits = expensive_tree_col_bucket(info).0;
            match side {
                JoinSide::Left => left_bits |= bits,
                JoinSide::Right => right_bits |= bits,
            }
        }
        pairs.push(PairProjectedItem {
            output: item.name.clone(),
            side,
            source: col.column.clone(),
        });
    }
    Some((
        PairProjectionSignature(pairs),
        CostBucket(left_bits),
        CostBucket(right_bits),
    ))
}

/// Inspect one step of a rule and return a `(key, candidate, left_shape, right_shape)` if eligible.
fn extract_rule_pair_candidate(
    rule_index: RuleIndex,
    step_pos: usize,
    call: &OperatorCall,
    meta: &WidenedRuleMeta,
    canon_left: &SourceAlias,
    canon_right: &SourceAlias,
) -> Option<(PairWidenGroupKey, PairWidenCandidate, Shape, Shape)> {
    let OperatorCall::Select(select) = call else {
        return None;
    };
    if select.probe != ProbeMark::Unmarked || select.count != CountMark::Unmarked {
        return None;
    }
    let [left_src, right_src] = select.sources.as_slice() else {
        return None;
    };
    if left_src.alias == SourceAlias::Unwritten
        || right_src.alias == SourceAlias::Unwritten
        || left_src.alias == right_src.alias
    {
        return None;
    }
    let SelectedColumns::Items(shared_items) = &select.columns else {
        return None;
    };
    let left_base = meta.bases.get(&left_src.step)?;
    let right_base = meta.bases.get(&right_src.step)?;
    if !matches!(
        left_base.owned,
        OwnedInput::Tree { .. } | OwnedInput::Catalog { .. }
    ) || !matches!(
        right_base.owned,
        OwnedInput::Tree { .. } | OwnedInput::Catalog { .. }
    ) {
        return None;
    }
    let (signature, proj_left_cost, proj_right_cost) = extract_pair_projection(
        shared_items,
        &left_src.alias,
        &right_src.alias,
        left_base,
        right_base,
    )?;
    let (canon_cond, cond_left_cost, cond_right_cost) = match &select.condition {
        RowCondition::Every => (RowCondition::Every, CostBucket(0_u8), CostBucket(0_u8)),
        RowCondition::Tested(cond) => {
            let norm = normalize_pair_expr(
                cond.as_ref(),
                &left_src.alias,
                &right_src.alias,
                canon_left,
                canon_right,
            )?;
            let (l_cost, r_cost) =
                pair_expr_costs(&norm, canon_left, canon_right, left_base, right_base)?;
            (RowCondition::Tested(norm.into()), l_cost, r_cost)
        }
    };
    let preserves_join_key = pair_preserves_join_key(
        &canon_cond,
        canon_left,
        canon_right,
        left_base,
        right_base,
        &signature.0,
    );
    let key = PairWidenGroupKey {
        left_base: left_base.owned.clone(),
        right_base: right_base.owned.clone(),
        condition: canon_cond,
        left_cost: CostBucket(proj_left_cost.0 | cond_left_cost.0),
        right_cost: CostBucket(proj_right_cost.0 | cond_right_cost.0),
    };
    let candidate = PairWidenCandidate {
        rule_index,
        step_index: StepNumber::from(step_pos),
        left_base_step: left_src.step,
        right_base_step: right_src.step,
        preserves_join_key,
        signature,
    };
    Some((
        key,
        candidate,
        left_base.shape.clone(),
        right_base.shape.clone(),
    ))
}

/// Inspect one rule's steps and record eligible two-source base joins into `buckets`.
fn collect_rule_pair_candidates(
    rule_index: RuleIndex,
    planned: &PlannedRule,
    meta: &WidenedRuleMeta,
    canon_left: &SourceAlias,
    canon_right: &SourceAlias,
    buckets: &mut Vec<PairGroupBucket>,
    group_index: &mut FxHashMap<PairWidenGroupKey, WidenGroupIndex>,
) {
    for (step_pos, call) in planned.steps.iter().enumerate() {
        let Some((key, candidate, left_shape, right_shape)) =
            extract_rule_pair_candidate(rule_index, step_pos, call, meta, canon_left, canon_right)
        else {
            continue;
        };
        let slot = if let Some(&existing) = group_index.get(&key) {
            existing
        } else {
            let next_slot = WidenGroupIndex(buckets.len());
            let _prev = group_index.insert(key.clone(), next_slot);
            buckets.push(PairGroupBucket {
                key,
                left_shape,
                right_shape,
                distinct_signatures: FxHashSet::default(),
                union_cols: FxHashSet::default(),
                candidates: Vec::new(),
            });
            next_slot
        };
        if let Some(bucket) = buckets.get_mut(slot.0) {
            let _ins = bucket
                .distinct_signatures
                .insert(candidate.signature.clone());
            for item in &candidate.signature.0 {
                let _col = bucket.union_cols.insert((item.side, item.source.clone()));
            }
            bucket.candidates.push(candidate);
        }
    }
}
