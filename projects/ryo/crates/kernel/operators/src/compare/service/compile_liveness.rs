//! Binding dependency analysis and backward semi-join liveness pass for Stage-2 compilation.

use super::super::schema::{
    CompiledCompareExpr, CompiledCompareMatcher, CompiledComparePred, CompiledCycleSpec,
    CompiledEmitField, CompiledJoinKeyPair, CompiledJoinStep, CompiledSubquery, CycleId,
    JoinStepMode, SubqueryId,
};
use ryo_plan::compare_plan::types::{CompareEmitAnchor, CompareExpr, ComparePredicate};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Collect all syntactic binding indices (`< limit`) referenced anywhere inside a `CompareExpr`.
fn expr_bindings_bounded(expr: &CompareExpr, limit: usize, out: &mut BTreeSet<usize>) {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            CompareExpr::Column(col_ref) => {
                let idx = usize::from(col_ref.binding);
                if idx < limit {
                    out.extend([idx]);
                }
            }
            CompareExpr::Tuple(items) => stack.extend(items.iter()),
            CompareExpr::Concat(lhs, rhs)
            | CompareExpr::Add(lhs, rhs)
            | CompareExpr::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            CompareExpr::Capture(inner, _)
            | CompareExpr::Lower(inner)
            | CompareExpr::StripPrefix(inner, _)
            | CompareExpr::StripSuffix(inner, _)
            | CompareExpr::CharLen(inner)
            | CompareExpr::NaturalKey(inner) => stack.push(inner),
            CompareExpr::Text(_)
            | CompareExpr::Number(_)
            | CompareExpr::TextSet(_)
            | CompareExpr::NumberSet(_)
            | CompareExpr::TupleSet(_) => {}
        }
    }
}

/// Collect all outer binding indices (`< limit`) referenced anywhere inside a `ComparePredicate`.
pub(super) fn pred_bindings(pred: &ComparePredicate, limit: usize, out: &mut BTreeSet<usize>) {
    let mut stack = vec![pred];
    while let Some(cur) = stack.pop() {
        match cur {
            ComparePredicate::True => {}
            ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            ComparePredicate::Compare(comp) => {
                expr_bindings_bounded(&comp.left, limit, out);
                expr_bindings_bounded(&comp.right, limit, out);
            }
            ComparePredicate::NotExists { predicate, .. }
            | ComparePredicate::Exists { predicate, .. } => stack.push(predicate),
            ComparePredicate::Count { predicate, rhs, .. } => {
                stack.push(predicate);
                expr_bindings_bounded(rhs, limit, out);
            }
            ComparePredicate::Cyclic {
                from_expr, to_expr, ..
            } => {
                expr_bindings_bounded(from_expr, limit, out);
                expr_bindings_bounded(to_expr, limit, out);
            }
        }
    }
}

/// Collect all binding indices (`< limit`) referenced by a compiled expression (iterative).
fn compiled_expr_bindings(expr: &CompiledCompareExpr, limit: usize, out: &mut BTreeSet<usize>) {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            CompiledCompareExpr::Column(col_ref) => {
                let idx = usize::from(col_ref.binding);
                if idx < limit {
                    out.extend([idx]);
                }
            }
            CompiledCompareExpr::Tuple(items) => stack.extend(items.iter()),
            CompiledCompareExpr::Concat(lhs, rhs)
            | CompiledCompareExpr::Add(lhs, rhs)
            | CompiledCompareExpr::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            CompiledCompareExpr::Capture(inner, _)
            | CompiledCompareExpr::Lower(inner)
            | CompiledCompareExpr::StripPrefix(inner, _)
            | CompiledCompareExpr::StripSuffix(inner, _)
            | CompiledCompareExpr::CharLen(inner)
            | CompiledCompareExpr::NaturalKey(inner) => stack.push(inner),
            CompiledCompareExpr::Text(_) | CompiledCompareExpr::Number(_) => {}
        }
    }
}

/// Worklist item unifying compiled predicate and compiled subquery liveness traversal.
enum CompiledLivenessItem<'a> {
    /// Compiled predicate node.
    Pred(&'a CompiledComparePred),
    /// Compiled hoisted subquery.
    Sub(&'a CompiledSubquery),
}

/// Collect all outer binding indices (`< limit`) referenced by `probe_expr` across `key_pairs`.
fn collect_probe_key_bindings(
    key_pairs: &[CompiledJoinKeyPair],
    limit: usize,
    out: &mut BTreeSet<usize>,
) {
    for pair in key_pairs {
        compiled_expr_bindings(&pair.probe_expr, limit, out);
    }
}

/// Drain `work` collecting all outer binding indices (`< limit`) into `out`.
fn drain_compiled_liveness<'a>(
    mut work: Vec<CompiledLivenessItem<'a>>,
    limit: usize,
    subqueries: &'a [CompiledSubquery],
    cycles: &[CompiledCycleSpec],
    out: &mut BTreeSet<usize>,
) {
    while let Some(item) = work.pop() {
        match item {
            CompiledLivenessItem::Pred(pred) => match pred {
                CompiledComparePred::True => {}
                CompiledComparePred::And(lhs, rhs) | CompiledComparePred::Or(lhs, rhs) => {
                    work.push(CompiledLivenessItem::Pred(rhs));
                    work.push(CompiledLivenessItem::Pred(lhs));
                }
                CompiledComparePred::Compare(comp) => {
                    compiled_expr_bindings(&comp.left, limit, out);
                    if let CompiledCompareMatcher::Scalar(rhs) = &comp.matcher {
                        compiled_expr_bindings(rhs, limit, out);
                    }
                }
                CompiledComparePred::Subquery(id) => {
                    if let Some(sub) = subqueries.get(id.0) {
                        work.push(CompiledLivenessItem::Sub(sub));
                    }
                }
                CompiledComparePred::Cycle(id) => {
                    if let Some(spec) = cycles.get(id.0) {
                        compiled_expr_bindings(&spec.from_expr, limit, out);
                        compiled_expr_bindings(&spec.to_expr, limit, out);
                    }
                }
            },
            CompiledLivenessItem::Sub(spec) => match spec {
                CompiledSubquery::Antijoin(anti) => {
                    collect_probe_key_bindings(&anti.key_pairs, limit, out);
                    work.extend(
                        anti.inner_local_filters
                            .iter()
                            .chain(anti.residual.iter())
                            .map(CompiledLivenessItem::Pred),
                    );
                }
                CompiledSubquery::GroupCount(gc) => {
                    compiled_expr_bindings(&gc.rhs, limit, out);
                    collect_probe_key_bindings(&gc.key_pairs, limit, out);
                    work.extend(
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

/// Collect all outer binding indices (`< limit`) referenced by a compiled predicate tree.
fn compiled_pred_bindings(
    pred: &CompiledComparePred,
    limit: usize,
    subqueries: &[CompiledSubquery],
    cycles: &[CompiledCycleSpec],
    out: &mut BTreeSet<usize>,
) {
    drain_compiled_liveness(
        vec![CompiledLivenessItem::Pred(pred)],
        limit,
        subqueries,
        cycles,
        out,
    );
}

/// Collect all outer binding indices (`< limit`) referenced by a compiled subquery.
fn compiled_subquery_bindings(
    spec: &CompiledSubquery,
    limit: usize,
    subqueries: &[CompiledSubquery],
    cycles: &[CompiledCycleSpec],
    out: &mut BTreeSet<usize>,
) {
    drain_compiled_liveness(
        vec![CompiledLivenessItem::Sub(spec)],
        limit,
        subqueries,
        cycles,
        out,
    );
}

/// Collect bindings read by one join step's probe keys and filters into `live`.
fn collect_step_live_bindings(
    step: &CompiledJoinStep,
    limit: usize,
    subqueries: &[CompiledSubquery],
    cycles: &[CompiledCycleSpec],
    live: &mut BTreeSet<usize>,
) {
    for pair in &step.key_pairs {
        compiled_expr_bindings(&pair.probe_expr, limit, live);
    }
    for pred in &step.post_step_filters {
        compiled_pred_bindings(pred, limit, subqueries, cycles, live);
    }
    for pred in &step.right_local_filters {
        compiled_pred_bindings(pred, limit, subqueries, cycles, live);
    }
}

/// Remove bindings in `active` that are no longer live in `after`, returning cleared slot indices.
fn compute_step_clears(active: &mut BTreeSet<usize>, after: &BTreeSet<usize>) -> Box<[Count]> {
    let mut to_clear = Vec::new();
    active.retain(|&slot| {
        if after.contains(&slot) {
            true
        } else {
            to_clear.push(Count(slot));
            false
        }
    });
    to_clear.into_boxed_slice()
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
    let limit = refs.binding_count;
    let mut live = BTreeSet::new();
    match refs.anchor {
        CompareEmitAnchor::SpanColumn(col) | CompareEmitAnchor::FileColumn(col) => {
            live.extend([usize::from(col.binding)]);
        }
    }
    for field in refs.fields {
        compiled_expr_bindings(&field.expr, limit, &mut live);
    }
    for pred in refs.residuals {
        compiled_pred_bindings(pred, limit, refs.subqueries, refs.cycles, &mut live);
    }
    for &sub_id in refs.top_subqueries {
        if let Some(sub) = refs.subqueries.get(sub_id.0) {
            compiled_subquery_bindings(sub, limit, refs.subqueries, refs.cycles, &mut live);
        }
    }
    for &cyc_id in refs.top_cycles {
        if let Some(spec) = refs.cycles.get(cyc_id.0) {
            compiled_expr_bindings(&spec.from_expr, limit, &mut live);
            compiled_expr_bindings(&spec.to_expr, limit, &mut live);
        }
    }
    let mut live_after: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); steps.len()];
    for (idx, step) in steps.iter_mut().enumerate().rev() {
        let right = usize::from(step.right_binding);
        if let Some(slot) = live_after.get_mut(idx) {
            slot.clone_from(&live);
        }
        step.mode = if live.contains(&right) {
            JoinStepMode::InnerJoin
        } else {
            JoinStepMode::SemiJoin
        };
        collect_step_live_bindings(step, limit, refs.subqueries, refs.cycles, &mut live);
    }
    let empty_live = BTreeSet::new();
    let mut active: BTreeSet<usize> = BTreeSet::new();
    active.extend([refs.seed_binding]);
    for (idx, step) in steps.iter_mut().enumerate() {
        let right = usize::from(step.right_binding);
        if step.mode == JoinStepMode::InnerJoin {
            active.extend([right]);
        }
        let after = live_after.get(idx).unwrap_or(&empty_live);
        step.clear_after = compute_step_clears(&mut active, after);
    }
}
