//! Expression canonicalization, binding extraction, and scalar equi-join classification.

use super::super::super::super::types::{CompareExpr, ComparePredicate, ScalarEquiDir};
use super::super::schema::{CanonExpr, LinearCoeff, PlanTextSlice};
use super::super::types::{CanonWork, CanonWorkState};
use super::join_fold;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::table::types::Count;

impl<'a> CanonWorkState<'a> {
    /// Expand one `CompareExpr` node onto the post-order canonicalization stacks.
    fn visit_node(&mut self, cur: &'a CompareExpr) {
        match cur {
            CompareExpr::Tuple(items) => {
                self.work.push(CanonWork::BuildTuple(Count(items.len())));
                self.work.extend(items.iter().rev().map(CanonWork::Visit));
            }
            CompareExpr::Concat(lhs, rhs) => {
                self.work.push(CanonWork::BuildConcat);
                self.work.push(CanonWork::Visit(rhs));
                self.work.push(CanonWork::Visit(lhs));
            }
            CompareExpr::Capture(inner, pattern) => {
                self.work
                    .push(CanonWork::BuildCapture(PlanTextSlice(pattern.as_ref())));
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::Lower(inner) => {
                self.work.push(CanonWork::BuildLower);
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::StripPrefix(inner, prefix) => {
                self.work
                    .push(CanonWork::BuildStripPrefix(PlanTextSlice(prefix.as_ref())));
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::StripSuffix(inner, suffix) => {
                self.work
                    .push(CanonWork::BuildStripSuffix(PlanTextSlice(suffix.as_ref())));
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::CharLen(inner) => {
                self.work.push(CanonWork::BuildCharLen);
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::NaturalKey(inner) => {
                self.work.push(CanonWork::BuildNaturalKey);
                self.work.push(CanonWork::Visit(inner));
            }
            CompareExpr::Add(lhs, rhs) => {
                self.work.push(CanonWork::BuildLinear(LinearCoeff(1_i128)));
                self.work.push(CanonWork::Visit(rhs));
                self.work.push(CanonWork::Visit(lhs));
            }
            CompareExpr::Subtract(lhs, rhs) => {
                self.work.push(CanonWork::BuildLinear(LinearCoeff(-1_i128)));
                self.work.push(CanonWork::Visit(rhs));
                self.work.push(CanonWork::Visit(lhs));
            }
            CompareExpr::Column(_)
            | CompareExpr::Text(_)
            | CompareExpr::Number(_)
            | CompareExpr::TextSet(_)
            | CompareExpr::NumberSet(_)
            | CompareExpr::TupleSet(_) => self.values.push(join_fold::canonicalize_leaf(cur)),
        }
    }
}

/// Canonicalize `expr` iteratively in post-order for algebraic cancellation detection.
fn canonicalize_expr(expr: &CompareExpr) -> CanonExpr {
    let mut state = CanonWorkState {
        work: Vec::with_capacity(8_usize),
        values: Vec::with_capacity(8_usize),
    };
    state.work.push(CanonWork::Visit(expr));
    while let Some(step) = state.work.pop() {
        match step {
            CanonWork::Visit(cur) => state.visit_node(cur),
            CanonWork::BuildTuple(count) => {
                let start = state.values.len().saturating_sub(count.0);
                let items = state.values.drain(start..).collect();
                state.values.push(CanonExpr::Tuple(items));
            }
            CanonWork::BuildConcat => {
                if let (Some(rhs), Some(lhs)) = (state.values.pop(), state.values.pop()) {
                    state.values.push(join_fold::fold_concat(lhs, rhs));
                }
            }
            CanonWork::BuildCapture(pattern) => {
                if let Some(inner) = state.values.pop() {
                    state.values.push(join_fold::fold_capture(inner, pattern));
                }
            }
            CanonWork::BuildLower => {
                if let Some(inner) = state.values.pop() {
                    state.values.push(join_fold::fold_lower(inner));
                }
            }
            CanonWork::BuildStripPrefix(prefix) => {
                if let Some(inner) = state.values.pop() {
                    state
                        .values
                        .push(join_fold::fold_strip_prefix(inner, prefix));
                }
            }
            CanonWork::BuildStripSuffix(suffix) => {
                if let Some(inner) = state.values.pop() {
                    state
                        .values
                        .push(join_fold::fold_strip_suffix(inner, suffix));
                }
            }
            CanonWork::BuildCharLen => {
                if let Some(inner) = state.values.pop() {
                    state.values.push(join_fold::fold_char_len(inner));
                }
            }
            CanonWork::BuildNaturalKey => {
                if let Some(inner) = state.values.pop() {
                    state.values.push(CanonExpr::NaturalKey(Box::new(inner)));
                }
            }
            CanonWork::BuildLinear(sign) => {
                if let (Some(rhs), Some(lhs)) = (state.values.pop(), state.values.pop()) {
                    state.values.push(join_fold::combine_linear(lhs, rhs, sign));
                }
            }
        }
    }
    match state.values.pop() {
        Some(found) => found,
        None => CanonExpr::ConstantOpaque,
    }
}

/// Collect binding indices that `expr` genuinely depends on after algebraic normalization.
pub(super) fn effective_expr_bindings(expr: &CompareExpr) -> FxHashSet<Count> {
    let canon = canonicalize_expr(expr);
    let mut out = FxHashSet::with_hasher(FxBuildHasher);
    let mut stack = vec![&canon];
    while let Some(cur) = stack.pop() {
        match cur {
            CanonExpr::Column(binding, _, _) => out.extend([*binding]),
            CanonExpr::Tuple(items) | CanonExpr::Concat(items) => stack.extend(items.iter()),
            CanonExpr::Capture(inner, _)
            | CanonExpr::Lower(inner)
            | CanonExpr::StripPrefix(inner, _)
            | CanonExpr::StripSuffix(inner, _)
            | CanonExpr::CharLen(inner)
            | CanonExpr::NaturalKey(inner) => stack.push(inner),
            CanonExpr::Linear { terms, .. } => {
                stack.extend(
                    terms
                        .iter()
                        .filter(|entry| entry.coeff.0 != 0_i128)
                        .map(|entry| &entry.term),
                );
            }
            CanonExpr::Text(_)
            | CanonExpr::ConstantOpaque
            | CanonExpr::Number(_)
            | CanonExpr::TextSet(_)
            | CanonExpr::NumberSet(_)
            | CanonExpr::TupleSet(_) => {}
        }
    }
    out
}

/// Collect all syntactic binding indices strictly less than `limit` in `expr` into `out`.
pub(super) fn collect_syntactic_bindings(
    expr: &CompareExpr,
    limit: Count,
    out: &mut FxHashSet<Count>,
) {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            CompareExpr::Column(col_ref) => {
                if col_ref.binding.0 < limit.0 {
                    out.extend([col_ref.binding]);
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

/// Classify whether two scalar expressions form a non-constant equi-join key between `joined` and `next_binding`.
pub(super) fn classify_scalar_equi_pair(
    left: &CompareExpr,
    right: &CompareExpr,
    joined: &FxHashSet<Count>,
    next_binding: Count,
) -> ScalarEquiDir {
    if matches!(left, CompareExpr::Tuple(_)) || matches!(right, CompareExpr::Tuple(_)) {
        return ScalarEquiDir::None;
    }
    let mut left_syn = FxHashSet::with_hasher(FxBuildHasher);
    let mut right_syn = FxHashSet::with_hasher(FxBuildHasher);
    collect_syntactic_bindings(left, Count(usize::MAX), &mut left_syn);
    collect_syntactic_bindings(right, Count(usize::MAX), &mut right_syn);
    let left_eff = effective_expr_bindings(left);
    let right_eff = effective_expr_bindings(right);

    let left_probes = !left_syn.is_empty()
        && left_syn.iter().all(|idx| joined.contains(idx))
        && !left_eff.is_empty()
        && left_eff.iter().all(|idx| joined.contains(idx));
    let right_builds = right_syn.len() == 1_usize
        && right_syn.contains(&next_binding)
        && right_eff.len() == 1_usize
        && right_eff.contains(&next_binding);
    if left_probes && right_builds {
        return ScalarEquiDir::LeftProbeRightBuild;
    }

    let right_probes = !right_syn.is_empty()
        && right_syn.iter().all(|idx| joined.contains(idx))
        && !right_eff.is_empty()
        && right_eff.iter().all(|idx| joined.contains(idx));
    let left_builds = left_syn.len() == 1_usize
        && left_syn.contains(&next_binding)
        && left_eff.len() == 1_usize
        && left_eff.contains(&next_binding);
    if right_probes && left_builds {
        return ScalarEquiDir::RightProbeLeftBuild;
    }
    ScalarEquiDir::None
}

/// Flatten top-level `And` conjuncts of `pred` in left-to-right order.
pub(super) fn flatten_conjuncts(pred: &ComparePredicate) -> Vec<&ComparePredicate> {
    let mut conjuncts = Vec::with_capacity(8_usize);
    let mut stack = vec![pred];
    while let Some(cur) = stack.pop() {
        match cur {
            ComparePredicate::True => {}
            ComparePredicate::And(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            ComparePredicate::Or(..)
            | ComparePredicate::Compare(_)
            | ComparePredicate::NotExists { .. }
            | ComparePredicate::Exists { .. }
            | ComparePredicate::Count { .. }
            | ComparePredicate::Cyclic { .. }
            | ComparePredicate::ReachableCount { .. } => conjuncts.push(cur),
        }
    }
    conjuncts
}
