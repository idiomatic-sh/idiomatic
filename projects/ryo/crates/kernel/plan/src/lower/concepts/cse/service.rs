//! Cross-rule multi-query CSE: projection-widening scan sharing.
mod pair_widen;
mod pair_widen_finalize;

use super::interface::CseServicePort;
use crate::expansion::types::RuleEmit;
use crate::lower::concepts::canonical::interface::ScanConditionServicePort;
use crate::lower::concepts::cse::types::CostBucket;
use crate::lower::concepts::cse::types::ExtractedProjection;
use crate::lower::concepts::cse::types::GroupBucket;
use crate::lower::concepts::cse::types::ProjectedPair;
use crate::lower::concepts::cse::types::ProjectionSignature;
use crate::lower::concepts::cse::types::ResolvedCandidate;
use crate::lower::concepts::cse::types::RuleIndex;
use crate::lower::concepts::cse::types::RuleStepKey;
use crate::lower::concepts::cse::types::TreeColumnInfo;
use crate::lower::concepts::cse::types::WidenCandidate;
use crate::lower::concepts::cse::types::WidenGroupIndex;
use crate::lower::concepts::cse::types::WidenGroupKey;
use crate::lower::concepts::cse::types::WidenPlan;
use crate::lower::concepts::cse::types::WidenReuse;
use crate::lower::concepts::cse::types::WidenStepAction;
use crate::lower::concepts::cse::types::WidenedGroupPlan;
use crate::lower::concepts::cse::types::WidenedRuleMeta;
use crate::lower::concepts::projection_bases::types::OwnedInput;
use crate::lower::concepts::projection_bases::types::ResolvedWorkerBase;
use crate::lower::constants::TREE_EDGES_CHILD_KEY_ORDINAL;
use crate::lower::constants::TREE_ELEMENTS_TEXT_ORDINAL;
use crate::lower::constants::TREE_ID_KEY_ORDINAL;
use crate::lower::constants::TREE_PLACES_LINE_COL_ORDINALS;
use crate::lower::types::Plan;
use crate::lower::types::PlannedRule;
use crate::lower::types::SchemaResolution;
use crate::lower::types::WorkerRule;
use crate::partition::types::RuleCut;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::CountedRows;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operands::types::SharedItems;
use ryo_operators::operands::types::Side;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;

/// Resolve physical native column ordinal for `col_name` in `base` + `base_shape`.
fn physical_tree_column(
    base: &OwnedInput,
    base_shape: &Shape,
    col_name: &ColumnName,
) -> Option<TreeColumnInfo> {
    let OwnedInput::Tree { form, columns, .. } = base else {
        return None;
    };
    let logical_idx = base_shape
        .as_ref()
        .iter()
        .position(|col| col.name == *col_name)?;
    let physical = columns
        .get(logical_idx)
        .copied()
        .unwrap_or_else(|| ColumnNumber::from(u32::try_from(logical_idx).unwrap_or(u32::MAX)));
    Some(TreeColumnInfo {
        form: *form,
        physical,
    })
}

/// Return the cost-isolation bitmask for one native tree column.
fn expensive_tree_col_bucket(info: TreeColumnInfo) -> CostBucket {
    let ordinal = u32::from(info.physical);
    CostBucket(match info.form {
        TreeForm::Elements if ordinal == TREE_ELEMENTS_TEXT_ORDINAL => 1_u8,
        TreeForm::Places if TREE_PLACES_LINE_COL_ORDINALS.contains(&ordinal) => 2_u8,
        TreeForm::Elements | TreeForm::Edges | TreeForm::Places | TreeForm::TokenLinks => 0_u8,
    })
}

/// Compute the cost-isolation bucket for a single-source scan over `base`.
fn scan_cost_bucket(
    base: &OwnedInput,
    base_shape: &Shape,
    projected: &[ColumnName],
    condition: &PlanExpression,
) -> CostBucket {
    if !matches!(base, OwnedInput::Tree { .. }) {
        return CostBucket(0_u8);
    }
    let mut bucket = 0_u8;
    for col_name in projected {
        if let Some(info) = physical_tree_column(base, base_shape, col_name) {
            bucket |= expensive_tree_col_bucket(info).0;
        }
    }
    let mut stack = vec![condition];
    while let Some(node) = stack.pop() {
        match node {
            PlanExpression::Column(col) => {
                if let Some(info) = physical_tree_column(base, base_shape, &col.column) {
                    bucket |= expensive_tree_col_bucket(info).0;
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
            PlanExpression::List(items) => {
                for item in items {
                    stack.push(item);
                }
            }
            PlanExpression::Call(call) => {
                for arg in &call.arguments {
                    stack.push(arg);
                }
            }
            PlanExpression::Literal(_) | PlanExpression::Number(_) => {}
        }
    }
    CostBucket(bucket)
}

/// Reports whether `projected` contains the unique key column of `TreeForm::Elements | Edges | Places`.
fn preserves_tree_unique_key(
    base: &OwnedInput,
    base_shape: &Shape,
    projected: &[ColumnName],
) -> Presence {
    let found = projected.iter().any(|col_name| {
        matches!(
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
        )
    });
    if found {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Insert one widening candidate into the bucket matching `key`.
fn record_widen_candidate(
    key: WidenGroupKey,
    base_shape: &Shape,
    candidate: WidenCandidate,
    buckets: &mut Vec<GroupBucket>,
    group_index: &mut FxHashMap<WidenGroupKey, WidenGroupIndex>,
) {
    let slot = if let Some(&existing) = group_index.get(&key) {
        existing
    } else {
        let next_slot = WidenGroupIndex(buckets.len());
        let _prev = group_index.insert(key.clone(), next_slot);
        buckets.push(GroupBucket {
            key,
            base_shape: base_shape.clone(),
            distinct_projections: FxHashSet::default(),
            union_set: FxHashSet::default(),
            candidates: Vec::new(),
        });
        next_slot
    };
    if let Some(bucket) = buckets.get_mut(slot.0) {
        let _ins = bucket
            .distinct_projections
            .insert(candidate.signature.clone());
        for col_name in &candidate.projected_sources {
            let _col_ins = bucket.union_set.insert(col_name.clone());
        }
        bucket.candidates.push(candidate);
    }
}

/// Extract distinct base column names and authored projection signature from `items`.
fn extract_projection_columns(
    projection: &SharedItems,
    orig_alias: &SourceAlias,
) -> Option<ExtractedProjection> {
    let items = projection.as_ref();
    let mut sources = Vec::with_capacity(items.len());
    let mut pairs = Vec::with_capacity(items.len());
    let mut seen_src_cols: FxHashSet<ColumnName> = FxHashSet::default();
    for item in items {
        let PlanExpression::Column(col) = &item.value else {
            return None;
        };
        if col.alias != SourceAlias::Unwritten && col.alias != *orig_alias {
            return None;
        }
        if !seen_src_cols.insert(col.column.clone()) {
            return None;
        }
        sources.push(col.column.clone());
        pairs.push(ProjectedPair {
            output: item.name.clone(),
            source: col.column.clone(),
        });
    }
    Some(ExtractedProjection {
        sources,
        signature: ProjectionSignature(pairs),
    })
}

/// Identify scans that can share a wider projection across worker rules.
#[derive(Debug)]
pub(super) struct CseService<I, N> {
    /// Shared with the lowering service.
    instruments: I,
    /// Normalization operations required by this pass.
    normalization: N,
}

impl<I: Instruments, N: ScanConditionServicePort> CseService<I, N> {
    /// Bind the recorder and normalization contract for this pass.
    pub(super) const fn new(instruments: I, normalization: N) -> Self {
        Self {
            instruments,
            normalization,
        }
    }

    /// Checks whether a `Select` consumer safely ignores extra columns on `scan_step`.
    fn select_consumer_is_widen_safe(
        &self,
        select: &SelectArguments,
        scan_step: StepNumber,
        orig_projected: &[ColumnName],
        base: &OwnedInput,
        base_shape: &Shape,
    ) -> Presence {
        if !select.sources.iter().any(|src| src.step == scan_step) {
            return Presence::Present;
        }
        let SelectedColumns::Items(shared) = &select.columns else {
            return Presence::Absent;
        };
        if select.sources.len() == 1_usize {
            // Every referenced column must already exist in `orig_projected`; otherwise an unqualified
            // literal fallback (e.g. `"text" as "tag"`) could be silently captured by a widened column.
            if self
                .normalization
                .references_projected_columns(select, scan_step, orig_projected)
                == Presence::Absent
            {
                return Presence::Absent;
            }
            let consumer_items = shared.as_ref();
            if consumer_items.len() < orig_projected.len() {
                return Presence::Present;
            }
            let consumer_src_cols: Vec<ColumnName> = consumer_items
                .iter()
                .filter_map(|item| {
                    if let PlanExpression::Column(col) = &item.value {
                        Some(col.column.clone())
                    } else {
                        None
                    }
                })
                .collect();
            return preserves_tree_unique_key(base, base_shape, &consumer_src_cols);
        }
        let mut seen_aliases: FxHashSet<&AliasName> = FxHashSet::default();
        for src in &select.sources {
            let SourceAlias::Written(name) = &src.alias else {
                return Presence::Absent;
            };
            if !seen_aliases.insert(name) {
                return Presence::Absent;
            }
        }
        self.normalization
            .references_projected_columns(select, scan_step, orig_projected)
    }

    /// Checks whether a consumer step inside `planned` safely ignores extra columns on `scan_step`
    /// and only references column names already present in `orig_projected`.
    fn consumer_is_widen_safe(
        &self,
        call: &OperatorCall,
        scan_step: StepNumber,
        orig_projected: &[ColumnName],
        base: &OwnedInput,
        base_shape: &Shape,
    ) -> Presence {
        let has_col = |name: &ColumnName| orig_projected.contains(name);
        let safe = match call {
            OperatorCall::Select(select) => {
                return self.select_consumer_is_widen_safe(
                    select,
                    scan_step,
                    orig_projected,
                    base,
                    base_shape,
                );
            }
            OperatorCall::Antijoin(args) => args.left != scan_step,
            OperatorCall::Axis(args) => args.from != scan_step,
            OperatorCall::SubtreeClass(args) => args.from != scan_step,
            OperatorCall::Project(args) => args.columns.iter().all(has_col),
            OperatorCall::GroupCount(args) => {
                args.keys.iter().all(has_col)
                    && match &args.distinct {
                        CountedRows::Every => true,
                        CountedRows::Distinct(col) => has_col(col),
                    }
            }
            OperatorCall::GroupDigest(args) => {
                args.keys.iter().all(has_col) && has_col(&args.distinct)
            }
            OperatorCall::AsOf(args) => {
                let left_ok = args.left != scan_step
                    || (args.left_on.iter().all(has_col)
                        && has_col(&args.left_order)
                        && args
                            .output
                            .iter()
                            .filter(|out| out.side == Side::Left)
                            .all(|out| has_col(&out.column)));
                let right_ok = args.right != scan_step
                    || (args.right_on.iter().all(has_col)
                        && has_col(&args.right_order)
                        && args
                            .output
                            .iter()
                            .filter(|out| out.side == Side::Right)
                            .all(|out| has_col(&out.column)));
                left_ok && right_ok
            }
            OperatorCall::OrderedMatch(args) => {
                let left_ok = args.left != scan_step
                    || (args.left_on.iter().all(has_col)
                        && has_col(&args.left_order)
                        && args
                            .output
                            .iter()
                            .filter(|out| out.side == Side::Left)
                            .all(|out| has_col(&out.column)));
                let right_ok = args.right != scan_step
                    || (args.right_on.iter().all(has_col)
                        && has_col(&args.right_order)
                        && args
                            .output
                            .iter()
                            .filter(|out| out.side == Side::Right)
                            .all(|out| has_col(&out.column)));
                left_ok && right_ok
            }
            OperatorCall::Base(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Union(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Follow(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::Worklist(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Order(_)
            | OperatorCall::Extend(_)
            | OperatorCall::Difference(_)
            | OperatorCall::Intersection(_)
            | OperatorCall::Rank(_)
            | OperatorCall::Words(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::Replace(_)
            | OperatorCall::Capture(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Prefixes(_) => false,
        };
        if safe {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Checks whether `step_num` in `planned` can directly reuse a widened scan without a wrapper.
    fn direct_reuse_safe(
        &self,
        consumers_of: &[Vec<StepNumber>],
        planned: &PlannedRule,
        step_num: StepNumber,
        projection: &SharedItems,
        resolved: &ResolvedWorkerBase,
        projected_sources: &[ColumnName],
    ) -> Presence {
        let base = &resolved.owned;
        let base_shape = &resolved.shape;
        if let RuleEmit::Written(written) = &planned.emit
            && written.step == step_num
        {
            return Presence::Absent;
        }
        if let RuleCut::Split(cut) = &planned.cut
            && cut.crossing.iter().any(|cross| cross.step == step_num)
        {
            return Presence::Absent;
        }
        let keeps_original_names = projection
            .as_ref()
            .iter()
            .zip(projected_sources.iter())
            .all(|(item, src)| item.name == *src);
        if !keeps_original_names {
            return Presence::Absent;
        }
        if preserves_tree_unique_key(base, base_shape, projected_sources) == Presence::Absent {
            return Presence::Absent;
        }
        if let Some(consumers) = consumers_of.get(usize::from(step_num)) {
            for &other_step in consumers {
                if let Some(other_call) = planned.steps.get(usize::from(other_step))
                    && self.consumer_is_widen_safe(
                        other_call,
                        step_num,
                        projected_sources,
                        base,
                        base_shape,
                    ) == Presence::Absent
                {
                    return Presence::Absent;
                }
            }
        }
        Presence::Present
    }

    /// Inspect one step of `planned` and record it into `buckets` if eligible for projection widening.
    fn collect_rule_widen_candidates(
        &self,
        rule_index: RuleIndex,
        planned: &PlannedRule,
        meta: &WidenedRuleMeta,
        canon_zero: &SourceAlias,
        buckets: &mut Vec<GroupBucket>,
        group_index: &mut FxHashMap<WidenGroupKey, WidenGroupIndex>,
    ) {
        for (step_pos, call) in planned.steps.iter().enumerate() {
            let OperatorCall::Select(select) = call else {
                continue;
            };
            if select.sources.len() != 1_usize
                || select.probe != ProbeMark::Unmarked
                || select.count != CountMark::Unmarked
            {
                continue;
            }
            let (RowCondition::Tested(cond), SelectedColumns::Items(shared_items)) =
                (&select.condition, &select.columns)
            else {
                continue;
            };
            let items = shared_items.as_ref();
            let Some(src) = select.sources.first().filter(|_| !items.is_empty()) else {
                continue;
            };
            let Some(resolved) = meta.bases.get(&src.step) else {
                continue;
            };
            if !matches!(
                resolved.owned,
                OwnedInput::Tree { .. } | OwnedInput::Catalog { .. }
            ) {
                continue;
            }
            let orig_alias = &src.alias;
            let cond_expr = cond.as_ref();
            let shape_cols = resolved.shape.as_ref();
            if self
                .normalization
                .resolves_condition(cond_expr, orig_alias, shape_cols)
                == Presence::Absent
            {
                continue;
            }
            let Some(ExtractedProjection {
                sources: projected_sources,
                signature,
            }) = extract_projection_columns(shared_items, orig_alias)
            else {
                continue;
            };
            if !projected_sources
                .iter()
                .all(|col_name| shape_cols.iter().any(|col| col.name == *col_name))
            {
                continue;
            }
            let canon_cond = self
                .normalization
                .scan_condition(select, cond_expr, orig_alias, canon_zero);
            let cost_bucket = scan_cost_bucket(
                &resolved.owned,
                &resolved.shape,
                &projected_sources,
                &canon_cond,
            );
            let step_num = StepNumber::from(step_pos);
            let reuse = if self.direct_reuse_safe(
                &meta.consumers,
                planned,
                step_num,
                shared_items,
                resolved,
                &projected_sources,
            ) == Presence::Present
            {
                WidenReuse::Direct
            } else {
                WidenReuse::Project
            };
            let key = WidenGroupKey {
                base: resolved.owned.clone(),
                condition: canon_cond,
                cost_bucket,
            };
            let candidate = WidenCandidate {
                rule_index,
                step_index: step_num,
                base_step: src.step,
                reuse,
                projected_sources,
                signature,
            };
            record_widen_candidate(key, &resolved.shape, candidate, buckets, group_index);
        }
    }
}

/// Decide per-signature reuse modes and build the final [`WidenPlan`] from collected buckets.
fn finalize_widen_groups(buckets: Vec<GroupBucket>, canon_zero: &SourceAlias) -> WidenPlan {
    let mut result = WidenPlan::default();
    for bucket in buckets {
        if bucket.distinct_projections.len() < 2_usize {
            continue;
        }
        let union_columns: Vec<ColumnName> = bucket
            .base_shape
            .as_ref()
            .iter()
            .filter(|col| bucket.union_set.contains(&col.name))
            .map(|col| col.name.clone())
            .collect();
        if union_columns.is_empty() {
            continue;
        }
        let mut proj_direct_ok: FxHashMap<ProjectionSignature, Presence> = FxHashMap::default();
        for candidate in &bucket.candidates {
            let exact_match = candidate.signature.0.len() == union_columns.len()
                && candidate.signature.0.iter().zip(union_columns.iter()).all(
                    |(pair, union_col)| pair.output == *union_col && pair.source == *union_col,
                );
            let can_direct = exact_match || candidate.reuse == WidenReuse::Direct;
            let entry = proj_direct_ok
                .entry(candidate.signature.clone())
                .or_insert(Presence::Present);
            if !can_direct {
                *entry = Presence::Absent;
            }
        }
        let mut distinct_wrappers: FxHashSet<ProjectionSignature> = FxHashSet::default();
        let mut resolved_candidates: Vec<ResolvedCandidate> =
            Vec::with_capacity(bucket.candidates.len());
        for candidate in bucket.candidates {
            let reuse = if proj_direct_ok.get(&candidate.signature) == Some(&Presence::Present) {
                WidenReuse::Direct
            } else {
                let _ins = distinct_wrappers.insert(candidate.signature.clone());
                WidenReuse::Project
            };
            resolved_candidates.push(ResolvedCandidate { candidate, reuse });
        }
        if 1_usize + distinct_wrappers.len() > bucket.distinct_projections.len() {
            continue;
        }
        let widened_items: Vec<SelectItem> = union_columns
            .iter()
            .map(|col_name| SelectItem {
                name: col_name.clone(),
                value: PlanExpression::Column(ExpressionColumn {
                    column: col_name.clone(),
                    alias: canon_zero.clone(),
                }),
            })
            .collect();
        let widened_call = OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: StepNumber::from(0_usize),
                alias: canon_zero.clone(),
            }],
            columns: SelectedColumns::Items(widened_items.into()),
            condition: RowCondition::Tested(bucket.key.condition.into()),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        });
        let group_idx = WidenGroupIndex(result.groups.len());
        for resolved in resolved_candidates {
            let key = RuleStepKey {
                rule: resolved.candidate.rule_index,
                step: resolved.candidate.step_index,
            };
            let _prev = result.actions.insert(
                key,
                WidenStepAction {
                    group_index: group_idx,
                    base_step: resolved.candidate.base_step,
                    reuse: resolved.reuse,
                },
            );
        }
        result.groups.push(WidenedGroupPlan { widened_call });
    }
    result
}

impl<I: Instruments, N: ScanConditionServicePort> CseServicePort for CseService<I, N> {
    /// Precompute cross-rule projection-widening groups across all `rules` in `build_logical_plan`.
    fn build_widen_plan(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        rule_metas: &[WidenedRuleMeta],
    ) -> WidenPlan {
        let point = concat!(module_path!(), stringify!(::build_widen_plan)).into();
        self.instruments.measure(point, || {
            let mut buckets: Vec<GroupBucket> = Vec::new();
            let mut group_index: FxHashMap<WidenGroupKey, WidenGroupIndex> = FxHashMap::default();
            let canon_zero = self.normalization.scan_alias();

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
                self.collect_rule_widen_candidates(
                    RuleIndex(rule_pos),
                    planned,
                    meta,
                    &canon_zero,
                    &mut buckets,
                    &mut group_index,
                );
            }

            let mut result = finalize_widen_groups(buckets, &canon_zero);
            pair_widen::populate_pair_widen_plan(plan, rules, rule_metas, &mut result);
            result
        })
    }
    /// Build a lightweight `Select(widened, orig_items, Every)` projection over a widened scan node.
    fn build_wrapper_projection(
        &self,
        orig_select: &SelectArguments,
    ) -> SchemaResolution<OperatorCall> {
        let SelectedColumns::Items(shared) = &orig_select.columns else {
            return SchemaResolution::Unresolved;
        };
        let items: Vec<SelectItem> = shared
            .as_ref()
            .iter()
            .map(|item| {
                let src_col = if let PlanExpression::Column(col) = &item.value {
                    col.column.clone()
                } else {
                    item.name.clone()
                };
                SelectItem {
                    name: item.name.clone(),
                    value: PlanExpression::Column(ExpressionColumn {
                        column: src_col,
                        alias: SourceAlias::Unwritten,
                    }),
                }
            })
            .collect();
        SchemaResolution::Resolved(OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: StepNumber::from(0_usize),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::Items(items.into()),
            condition: RowCondition::Every,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }))
    }
}
