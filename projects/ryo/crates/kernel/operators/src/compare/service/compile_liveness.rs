//! Binding dependency analysis and backward semi-join liveness pass for Stage-2 compilation.

use super::super::schema::{
    CompiledCompareExpr, CompiledCompareMatcher, CompiledComparePred, CompiledCycleSpec,
    CompiledEmitField, CompiledJoinStep, CompiledSubquery, CycleId, JoinStepMode, SubqueryId,
};
use ryo_language::Flag;
use ryo_plan::compare_plan::types::{CompareEmitAnchor, CompareExpr, ComparePredicate};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Unified syntactic worklist item for `pred_bindings` (single pass, zero nested worklists).
enum PlanBindingItem<'a> {
    /// Predicate subtree to traverse.
    Pred(&'a ComparePredicate),
    /// Expression subtree to traverse.
    Expr(&'a CompareExpr),
}

/// Collect all outer binding indices (`< limit`) referenced anywhere inside a `ComparePredicate`.
pub(super) fn pred_bindings(pred: &ComparePredicate, limit: usize, out: &mut BTreeSet<usize>) {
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
                    stack.push(PlanBindingItem::Expr(&comp.right));
                    stack.push(PlanBindingItem::Expr(&comp.left));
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
            },
            PlanBindingItem::Expr(cur) => match cur {
                CompareExpr::Column(col_ref) => {
                    let idx = usize::from(col_ref.binding);
                    if idx < limit {
                        out.extend([idx]);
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

/// Latest pipeline position where a binding slot is referenced.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LastUse {
    /// Binding is never read by any join step or clause tail.
    Never,
    /// Binding is last read during join step `idx` and can be cleared right after it.
    Step(usize),
    /// Binding is read by the clause tail (emit anchor, emit fields, residuals, subqueries, cycles).
    Tail,
}

/// Unified compiled worklist item covering predicates, expressions, and hoisted subqueries.
enum CompiledLivenessItem<'a> {
    /// Compiled predicate node.
    Pred(&'a CompiledComparePred),
    /// Compiled expression node.
    Expr(&'a CompiledCompareExpr),
    /// Compiled hoisted subquery.
    Sub(&'a CompiledSubquery),
}

/// Single-worklist backward liveness collector across compiled expressions, predicates, and subqueries.
struct LivenessCollector<'a> {
    /// All hoisted subqueries for the clause.
    subqueries: &'a [CompiledSubquery],
    /// All hoisted cycles for the clause.
    cycles: &'a [CompiledCycleSpec],
    /// Reusable unified traversal stack (zero per-step allocation).
    work: Vec<CompiledLivenessItem<'a>>,
    /// Latest reference position recorded per dense outer binding slot `0..binding_count`.
    last_use: Vec<LastUse>,
}

impl<'a> LivenessCollector<'a> {
    /// Seed liveness from the clause-tail anchor, emit fields, residuals, subqueries, and cycles.
    fn new(refs: &DownstreamRefs<'a>) -> Self {
        let mut collector = Self {
            subqueries: refs.subqueries,
            cycles: refs.cycles,
            work: Vec::with_capacity(16_usize),
            last_use: vec![LastUse::Never; refs.binding_count],
        };
        match refs.anchor {
            CompareEmitAnchor::SpanColumn(col) | CompareEmitAnchor::FileColumn(col) => {
                if let Some(slot) = collector.last_use.get_mut(usize::from(col.binding)) {
                    *slot = LastUse::Tail;
                }
            }
        }
        collector.work.extend(
            refs.fields
                .iter()
                .map(|field| CompiledLivenessItem::Expr(&field.expr)),
        );
        collector
            .work
            .extend(refs.residuals.iter().map(CompiledLivenessItem::Pred));
        for &sub_id in refs.top_subqueries {
            if let Some(sub) = refs.subqueries.get(sub_id.0) {
                collector.work.push(CompiledLivenessItem::Sub(sub));
            }
        }
        for &cyc_id in refs.top_cycles {
            if let Some(spec) = refs.cycles.get(cyc_id.0) {
                collector
                    .work
                    .push(CompiledLivenessItem::Expr(&spec.from_expr));
                collector
                    .work
                    .push(CompiledLivenessItem::Expr(&spec.to_expr));
            }
        }
        collector.drain(LastUse::Tail);
        collector
    }

    /// Report whether binding `idx` is live after the current step during backward traversal.
    fn is_live(&self, idx: usize) -> Flag {
        match self.last_use.get(idx) {
            Some(LastUse::Never) | None => Flag::Lowered,
            Some(LastUse::Step(_) | LastUse::Tail) => Flag::Raised,
        }
    }

    /// Queue all probe keys and filters of join step `step_idx` and mark first-seen bindings.
    fn record_step(&mut self, step_idx: usize, step: &'a CompiledJoinStep) {
        self.work.extend(
            step.key_pairs
                .iter()
                .map(|pair| CompiledLivenessItem::Expr(&pair.probe_expr)),
        );
        self.work.extend(
            step.post_step_filters
                .iter()
                .chain(step.right_local_filters.iter())
                .map(CompiledLivenessItem::Pred),
        );
        self.drain(LastUse::Step(step_idx));
    }

    /// Drain `self.work` in a single unified loop, marking any `LastUse::Never` binding with `tag`.
    fn drain(&mut self, tag: LastUse) {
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
                        if let Some(sub) = self.subqueries.get(id.0) {
                            self.work.push(CompiledLivenessItem::Sub(sub));
                        }
                    }
                    CompiledComparePred::Cycle(id) => {
                        if let Some(spec) = self.cycles.get(id.0) {
                            self.work.push(CompiledLivenessItem::Expr(&spec.from_expr));
                            self.work.push(CompiledLivenessItem::Expr(&spec.to_expr));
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

/// Bundled clause-tail references read after the join pipeline completes.
pub(super) struct DownstreamRefs<'a> {
    /// Total number of outer bindings.
    pub(super) binding_count: usize,
    /// Initial seed binding index scanned before `steps`.
    pub(super) seed_binding: usize,
    /// Emit anchor column.
    pub(super) anchor: CompareEmitAnchor,
    /// Structured emit fields.
    pub(super) fields: &'a [CompiledEmitField],
    /// Post-join residual predicates.
    pub(super) residuals: &'a [CompiledComparePred],
    /// Top-level hoisted subquery IDs.
    pub(super) top_subqueries: &'a [SubqueryId],
    /// Top-level hoisted cycle IDs.
    pub(super) top_cycles: &'a [CycleId],
    /// All hoisted subqueries for the clause.
    pub(super) subqueries: &'a [CompiledSubquery],
    /// All hoisted cycles for the clause.
    pub(super) cycles: &'a [CompiledCycleSpec],
}

/// Mark join steps whose right binding is never referenced downstream as `JoinStepMode::SemiJoin`.
pub(super) fn assign_semi_join_modes(refs: &DownstreamRefs<'_>, steps: &mut [CompiledJoinStep]) {
    if steps.is_empty() {
        return;
    }
    let mut modes = vec![JoinStepMode::SemiJoin; steps.len()];
    let mut materialized = vec![Flag::Lowered; refs.binding_count];
    if let Some(slot) = materialized.get_mut(refs.seed_binding) {
        *slot = Flag::Raised;
    }
    let last_use = {
        let mut collector = LivenessCollector::new(refs);
        for (idx, step) in steps.iter().enumerate().rev() {
            let right = usize::from(step.right_binding);
            let mode = if collector.is_live(right) == Flag::Raised {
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
            collector.record_step(idx, step);
        }
        collector.last_use
    };
    let mut clear_buckets: Vec<Vec<Count>> = vec![Vec::new(); steps.len()];
    for (binding, &is_mat) in materialized.iter().enumerate() {
        if is_mat != Flag::Raised {
            continue;
        }
        let target_step = match last_use.get(binding) {
            Some(LastUse::Never) => Some(0_usize),
            Some(LastUse::Step(step_idx)) => Some(*step_idx),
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
