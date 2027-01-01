//! Binding dependency analysis and backward semi-join liveness pass for Stage-2 compilation.

use super::super::super::ir::schema::{
    BindingIndex, CompareBindingCount, CompiledCompareExpr, CompiledCompareMatcher,
    CompiledComparePred, CompiledCycleSpec, CompiledJoinStep, CompiledSubquery, JoinStepMode,
    StepIndex,
};
use super::super::types::{
    CompiledLivenessItem, DownstreamRefs, LastUse, LivenessWorkState, PlanBindingItem,
};
use ryo_language::Flag;
use ryo_plan::compare_plan::types::{
    CompareEmitAnchor, CompareEmitWitness, CompareExpr, ComparePredicate,
};
use ryo_relations::table::types::Count;
use std::collections::BTreeSet;

/// Report whether `pred` references at least one outer binding index (`< limit`).
pub(super) fn has_binding_ref(pred: &ComparePredicate, limit: CompareBindingCount) -> Flag {
    let mut stack = Vec::with_capacity(8_usize);
    stack.push(PlanBindingItem::Pred(pred));
    while let Some(item) = stack.pop() {
        match item {
            PlanBindingItem::Pred(cur) => match cur {
                ComparePredicate::True => {}
                ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                    stack.push(PlanBindingItem::Pred(rhs));
                    stack.push(PlanBindingItem::Pred(lhs));
                }
                ComparePredicate::Compare(comp) => {
                    stack.push(PlanBindingItem::Expr(&comp.right_expr));
                    stack.push(PlanBindingItem::Expr(&comp.left_expr));
                }
                ComparePredicate::NotExists { predicate, .. }
                | ComparePredicate::Exists { predicate, .. } => {
                    stack.push(PlanBindingItem::Pred(predicate));
                }
                ComparePredicate::Count { predicate, rhs, .. } => {
                    stack.push(PlanBindingItem::Pred(predicate));
                    stack.push(PlanBindingItem::Expr(rhs));
                }
                ComparePredicate::Cyclic {
                    from_expr, to_expr, ..
                } => {
                    stack.push(PlanBindingItem::Expr(to_expr));
                    stack.push(PlanBindingItem::Expr(from_expr));
                }
                ComparePredicate::ReachableCount { from_expr, rhs, .. } => {
                    stack.push(PlanBindingItem::Expr(rhs));
                    stack.push(PlanBindingItem::Expr(from_expr));
                }
            },
            PlanBindingItem::Expr(cur) => match cur {
                CompareExpr::Column(col_ref) => {
                    if usize::from(col_ref.binding) < limit.0 {
                        return Flag::Raised;
                    }
                }
                CompareExpr::Tuple(items) => {
                    stack.extend(items.iter().map(PlanBindingItem::Expr));
                }
                CompareExpr::Concat(lhs, rhs)
                | CompareExpr::Add(lhs, rhs)
                | CompareExpr::Subtract(lhs, rhs) => {
                    stack.push(PlanBindingItem::Expr(rhs));
                    stack.push(PlanBindingItem::Expr(lhs));
                }
                CompareExpr::Capture(inner, _)
                | CompareExpr::Lower(inner)
                | CompareExpr::StripPrefix(inner, _)
                | CompareExpr::StripSuffix(inner, _)
                | CompareExpr::CharLen(inner)
                | CompareExpr::NaturalKey(inner) => stack.push(PlanBindingItem::Expr(inner)),
                CompareExpr::Text(_)
                | CompareExpr::Number(_)
                | CompareExpr::TextSet(_)
                | CompareExpr::NumberSet(_)
                | CompareExpr::TupleSet(_) => {}
            },
        }
    }
    Flag::Lowered
}

/// Populate `out` with all outer binding indices (`< limit`) referenced in `pred`.
pub(super) fn collect_pred_bindings(
    pred: &ComparePredicate,
    limit: CompareBindingCount,
    out: &mut BTreeSet<BindingIndex>,
) {
    let mut stack = Vec::with_capacity(8_usize);
    stack.push(PlanBindingItem::Pred(pred));
    while let Some(item) = stack.pop() {
        match item {
            PlanBindingItem::Pred(cur) => match cur {
                ComparePredicate::True => {}
                ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                    stack.push(PlanBindingItem::Pred(rhs));
                    stack.push(PlanBindingItem::Pred(lhs));
                }
                ComparePredicate::Compare(comp) => {
                    stack.push(PlanBindingItem::Expr(&comp.right_expr));
                    stack.push(PlanBindingItem::Expr(&comp.left_expr));
                }
                ComparePredicate::NotExists { predicate, .. }
                | ComparePredicate::Exists { predicate, .. } => {
                    stack.push(PlanBindingItem::Pred(predicate));
                }
                ComparePredicate::Count { predicate, rhs, .. } => {
                    stack.push(PlanBindingItem::Pred(predicate));
                    stack.push(PlanBindingItem::Expr(rhs));
                }
                ComparePredicate::Cyclic {
                    from_expr, to_expr, ..
                } => {
                    stack.push(PlanBindingItem::Expr(to_expr));
                    stack.push(PlanBindingItem::Expr(from_expr));
                }
                ComparePredicate::ReachableCount { from_expr, rhs, .. } => {
                    stack.push(PlanBindingItem::Expr(rhs));
                    stack.push(PlanBindingItem::Expr(from_expr));
                }
            },
            PlanBindingItem::Expr(cur) => match cur {
                CompareExpr::Column(col_ref) => {
                    let idx = usize::from(col_ref.binding);
                    if idx < limit.0 {
                        out.extend([BindingIndex(idx)]);
                    }
                }
                CompareExpr::Tuple(items) => {
                    stack.extend(items.iter().map(PlanBindingItem::Expr));
                }
                CompareExpr::Concat(lhs, rhs)
                | CompareExpr::Add(lhs, rhs)
                | CompareExpr::Subtract(lhs, rhs) => {
                    stack.push(PlanBindingItem::Expr(rhs));
                    stack.push(PlanBindingItem::Expr(lhs));
                }
                CompareExpr::Capture(inner, _)
                | CompareExpr::Lower(inner)
                | CompareExpr::StripPrefix(inner, _)
                | CompareExpr::StripSuffix(inner, _)
                | CompareExpr::CharLen(inner)
                | CompareExpr::NaturalKey(inner) => stack.push(PlanBindingItem::Expr(inner)),
                CompareExpr::Text(_)
                | CompareExpr::Number(_)
                | CompareExpr::TextSet(_)
                | CompareExpr::NumberSet(_)
                | CompareExpr::TupleSet(_) => {}
            },
        }
    }
}

impl<'a> LivenessWorkState<'a> {
    /// Drain `self.work` marking every unvisited outer binding slot with `tag`.
    fn drain(
        &mut self,
        subqueries: &'a [CompiledSubquery],
        cycles: &'a [CompiledCycleSpec],
        tag: LastUse,
    ) {
        while let Some(item) = self.work.pop() {
            match item {
                CompiledLivenessItem::Expr(expr) => match expr {
                    CompiledCompareExpr::Column(col_ref) => {
                        if let Some(slot) = self.last_use.get_mut(usize::from(col_ref.binding))
                            && *slot == LastUse::Never
                        {
                            *slot = tag;
                        }
                    }
                    CompiledCompareExpr::Tuple(items) => {
                        self.work
                            .extend(items.iter().map(CompiledLivenessItem::Expr));
                    }
                    CompiledCompareExpr::Concat(lhs, rhs)
                    | CompiledCompareExpr::Add(lhs, rhs)
                    | CompiledCompareExpr::Subtract(lhs, rhs) => {
                        self.work.push(CompiledLivenessItem::Expr(rhs));
                        self.work.push(CompiledLivenessItem::Expr(lhs));
                    }
                    CompiledCompareExpr::Capture(inner, _)
                    | CompiledCompareExpr::Lower(inner)
                    | CompiledCompareExpr::StripPrefix(inner, _)
                    | CompiledCompareExpr::StripSuffix(inner, _)
                    | CompiledCompareExpr::CharLen(inner)
                    | CompiledCompareExpr::NaturalKey(inner) => {
                        self.work.push(CompiledLivenessItem::Expr(inner));
                    }
                    CompiledCompareExpr::Text(_) | CompiledCompareExpr::Number(_) => {}
                },
                CompiledLivenessItem::Pred(pred) => match pred {
                    CompiledComparePred::True => {}
                    CompiledComparePred::And(lhs, rhs) | CompiledComparePred::Or(lhs, rhs) => {
                        self.work.push(CompiledLivenessItem::Pred(rhs));
                        self.work.push(CompiledLivenessItem::Pred(lhs));
                    }
                    CompiledComparePred::Compare(comp) => {
                        self.work.push(CompiledLivenessItem::Expr(&comp.left));
                        if let CompiledCompareMatcher::Scalar(rhs) = &comp.matcher {
                            self.work.push(CompiledLivenessItem::Expr(rhs));
                        }
                    }
                    CompiledComparePred::Subquery(id) => {
                        if let Some(sub) = subqueries.get(id.0) {
                            self.work.push(CompiledLivenessItem::Sub(sub));
                        }
                    }
                    CompiledComparePred::Cycle(id) => {
                        if let Some(spec) = cycles.get(id.0) {
                            match spec {
                                CompiledCycleSpec::Cyclic {
                                    from_expr, to_expr, ..
                                } => {
                                    self.work.push(CompiledLivenessItem::Expr(from_expr));
                                    self.work.push(CompiledLivenessItem::Expr(to_expr));
                                }
                                CompiledCycleSpec::ReachableCount { from_expr, rhs, .. } => {
                                    self.work.push(CompiledLivenessItem::Expr(from_expr));
                                    self.work.push(CompiledLivenessItem::Expr(rhs));
                                }
                            }
                        }
                    }
                },
                CompiledLivenessItem::Sub(spec) => match spec {
                    CompiledSubquery::Antijoin(anti) => {
                        self.work.extend(
                            anti.key_pairs
                                .iter()
                                .map(|pair| CompiledLivenessItem::Expr(&pair.probe_expr)),
                        );
                        self.work.extend(
                            anti.inner_local_filters
                                .iter()
                                .chain(anti.residual.iter())
                                .map(CompiledLivenessItem::Pred),
                        );
                    }
                    CompiledSubquery::GroupCount(gc) => {
                        self.work.push(CompiledLivenessItem::Expr(&gc.rhs));
                        self.work.extend(
                            gc.key_pairs
                                .iter()
                                .map(|pair| CompiledLivenessItem::Expr(&pair.probe_expr)),
                        );
                        self.work.extend(
                            gc.inner_local_filters
                                .iter()
                                .chain(gc.residual.iter())
                                .map(CompiledLivenessItem::Pred),
                        );
                    }
                },
            }
        }
    }
}

/// Assign `JoinStepMode::SemiJoin` and `clear_after` slots across `steps` via backward liveness.
pub(super) fn assign_semi_join_modes(refs: &DownstreamRefs<'_>, steps: &mut [CompiledJoinStep]) {
    if steps.is_empty() {
        return;
    }
    let mut state = LivenessWorkState {
        work: Vec::with_capacity(16_usize),
        last_use: vec![LastUse::Never; refs.binding_count.0],
    };
    match refs.anchor {
        CompareEmitAnchor::SpanColumn(col) | CompareEmitAnchor::FileColumn(col) => {
            if let Some(slot) = state.last_use.get_mut(usize::from(col.binding)) {
                *slot = LastUse::Tail;
            }
        }
    }
    if let CompareEmitWitness::WitnessColumn(col) = refs.witness
        && let Some(slot) = state.last_use.get_mut(usize::from(col.binding))
    {
        *slot = LastUse::Tail;
    }
    state.work.extend(
        refs.fields
            .iter()
            .map(|field| CompiledLivenessItem::Expr(&field.expr)),
    );
    state
        .work
        .extend(refs.residuals.iter().map(CompiledLivenessItem::Pred));
    for &sub_id in refs.top_subqueries {
        if let Some(sub) = refs.subqueries.get(sub_id.0) {
            state.work.push(CompiledLivenessItem::Sub(sub));
        }
    }
    for &cyc_id in refs.top_cycles {
        if let Some(spec) = refs.cycles.get(cyc_id.0) {
            match spec {
                CompiledCycleSpec::Cyclic {
                    from_expr, to_expr, ..
                } => {
                    state.work.push(CompiledLivenessItem::Expr(from_expr));
                    state.work.push(CompiledLivenessItem::Expr(to_expr));
                }
                CompiledCycleSpec::ReachableCount { from_expr, rhs, .. } => {
                    state.work.push(CompiledLivenessItem::Expr(from_expr));
                    state.work.push(CompiledLivenessItem::Expr(rhs));
                }
            }
        }
    }
    state.drain(refs.subqueries, refs.cycles, LastUse::Tail);
    let mut modes = vec![JoinStepMode::SemiJoin; steps.len()];
    let mut materialized = vec![Flag::Lowered; refs.binding_count.0];
    if let Some(slot) = materialized.get_mut(refs.seed_binding.0) {
        *slot = Flag::Raised;
    }
    for (idx, step) in steps.iter().enumerate().rev() {
        let right = usize::from(step.right_binding);
        let live = matches!(
            state.last_use.get(right),
            Some(LastUse::Step(_) | LastUse::Tail)
        );
        let mode = if live {
            if let Some(slot) = materialized.get_mut(right) {
                *slot = Flag::Raised;
            }
            JoinStepMode::InnerJoin
        } else {
            JoinStepMode::SemiJoin
        };
        if let Some(mode_slot) = modes.get_mut(idx) {
            *mode_slot = mode;
        }
        state.work.extend(
            step.key_pairs
                .iter()
                .map(|pair| CompiledLivenessItem::Expr(&pair.probe_expr)),
        );
        state.work.extend(
            step.post_step_filters
                .iter()
                .chain(step.right_local_filters.iter())
                .map(CompiledLivenessItem::Pred),
        );
        state.drain(refs.subqueries, refs.cycles, LastUse::Step(StepIndex(idx)));
    }
    let mut clear_buckets: Vec<Vec<Count>> = vec![Vec::new(); steps.len()];
    for (binding, &is_mat) in materialized.iter().enumerate() {
        if is_mat != Flag::Raised {
            continue;
        }
        let target_step = match state.last_use.get(binding) {
            Some(LastUse::Never) => Some(0_usize),
            Some(LastUse::Step(step_idx)) => Some(step_idx.0),
            Some(LastUse::Tail) | None => None,
        };
        if let Some(step_idx) = target_step
            && let Some(bucket) = clear_buckets.get_mut(step_idx)
        {
            bucket.push(Count(binding));
        }
    }
    for ((step, mode), clears) in steps.iter_mut().zip(modes).zip(clear_buckets) {
        step.mode = mode;
        step.clear_after = clears;
    }
}
