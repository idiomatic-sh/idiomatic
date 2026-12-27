//! Algebraic normalization and Stage-2 Cartesian join connectivity validation.

mod canon;
mod subquery;

use self::canon::{effective_expr_bindings_impl, syntactic_expr_bindings_bounded};
use self::subquery::{SubqueryScratch, validate_all_subqueries};
use super::super::errors::ComparePlanError;
use super::super::types::{CompareClause, CompareExpr, ComparePredicate};
use crate::pattern_plan::types::Comparison;
use std::collections::BTreeSet;

/// Closed verdict for whether a join condition or correlation check succeeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JoinVerdict {
    /// Condition did not hold.
    No,
    /// Condition held.
    Yes,
}

/// Reachability state of one binding in the join hypergraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BindingReach {
    /// Binding has not yet been reached from binding 0.
    Unreached,
    /// Binding is reachable from binding 0 via non-constant equi-join keys.
    Reached,
}

/// Collect all binding indices that `expr` genuinely depends on after algebraic normalization.
///
/// Expressions that simplify to constants (such as `a.val - a.val` or `(a.val + 1) - a.val`)
/// return an empty set so they can never masquerade as connecting equi-join keys.
pub fn effective_expr_bindings(expr: &CompareExpr, out: &mut BTreeSet<usize>) {
    effective_expr_bindings_impl(expr, out);
}

/// Classification of one scalar equality pair relative to `joined` bindings and `next_binding`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarEquiDir {
    /// Does not form a non-constant scalar equi-join key between `joined` and `next_binding`.
    None,
    /// Left expression probes `joined`, right expression builds on `next_binding`.
    LeftProbeRightBuild,
    /// Right expression probes `joined`, left expression builds on `next_binding`.
    RightProbeLeftBuild,
}

/// Test whether `(probe_expr, build_expr)` is both syntactically evaluable on its own side AND
/// genuinely non-constant on both sides after algebraic and regex-constancy normalization.
///
/// Syntactic availability is checked STRICTLY: `build_expr` MUST ONLY reference `next_binding`
/// (never foreign bindings from `joined`, even if they algebraically cancel such as
/// `b.val + a.val - a.val`), and `probe_expr` MUST ONLY reference bindings already in `joined`.
/// Algebraic and regex-constancy normalization is applied purely as a REJECTION filter to forbid
/// constant or zero-information keys (such as `a.val - a.val` or `capture(a.file, "^()")`).
fn side_pair_valid(
    probe_syn: &BTreeSet<usize>,
    build_syn: &BTreeSet<usize>,
    probe_eff: &BTreeSet<usize>,
    build_eff: &BTreeSet<usize>,
    joined: &BTreeSet<usize>,
    next_binding: usize,
) -> JoinVerdict {
    let probe_syn_ok = !probe_syn.is_empty() && probe_syn.iter().all(|idx| joined.contains(idx));
    let build_syn_ok = build_syn.len() == 1_usize && build_syn.contains(&next_binding);
    let probe_eff_ok = !probe_eff.is_empty() && probe_eff.iter().all(|idx| joined.contains(idx));
    let build_eff_ok = build_eff.len() == 1_usize && build_eff.contains(&next_binding);
    if probe_syn_ok && build_syn_ok && probe_eff_ok && build_eff_ok {
        JoinVerdict::Yes
    } else {
        JoinVerdict::No
    }
}

/// Test whether two scalar expressions form a genuine, syntactically safe, non-constant equi-join key.
#[must_use]
pub fn match_scalar_equi_pair(
    left: &CompareExpr,
    right: &CompareExpr,
    joined: &BTreeSet<usize>,
    next_binding: usize,
) -> ScalarEquiDir {
    if matches!(left, CompareExpr::Tuple(_)) || matches!(right, CompareExpr::Tuple(_)) {
        return ScalarEquiDir::None;
    }
    let mut left_syn = BTreeSet::new();
    let mut right_syn = BTreeSet::new();
    syntactic_expr_bindings_bounded(left, usize::MAX, &mut left_syn);
    syntactic_expr_bindings_bounded(right, usize::MAX, &mut right_syn);

    let mut left_eff = BTreeSet::new();
    let mut right_eff = BTreeSet::new();
    effective_expr_bindings(left, &mut left_eff);
    effective_expr_bindings(right, &mut right_eff);

    if side_pair_valid(
        &left_syn,
        &right_syn,
        &left_eff,
        &right_eff,
        joined,
        next_binding,
    ) == JoinVerdict::Yes
    {
        return ScalarEquiDir::LeftProbeRightBuild;
    }
    if side_pair_valid(
        &right_syn,
        &left_syn,
        &right_eff,
        &left_eff,
        joined,
        next_binding,
    ) == JoinVerdict::Yes
    {
        return ScalarEquiDir::RightProbeLeftBuild;
    }
    ScalarEquiDir::None
}

/// Directed hypergraph encoding `probe_bindings -> target_binding` equi-join dependencies
/// along with reachability propagation state.
struct JoinGraph {
    /// For each binding `u`, hyperedge indices that require `u` in their probe set.
    dependents: Vec<Vec<usize>>,
    /// Number of unjoined prerequisite bindings remaining for each hyperedge.
    remaining_prereqs: Vec<usize>,
    /// Target binding unlocked once `remaining_prereqs[edge_id]` reaches zero.
    targets: Vec<usize>,
    /// Reachability status for each binding.
    reached: Vec<BindingReach>,
    /// Count of bindings reached so far.
    joined_count: usize,
    /// Worklist of newly reached bindings whose outgoing edges await propagation.
    ready: Vec<usize>,
}

impl JoinGraph {
    /// Create a join hypergraph sized for `binding_count` bindings with binding 0 initially reached.
    fn with_bindings(binding_count: usize) -> Self {
        let mut reached = vec![BindingReach::Unreached; binding_count];
        if let Some(first) = reached.first_mut() {
            *first = BindingReach::Reached;
        }
        let mut ready = Vec::with_capacity(binding_count);
        ready.push(0_usize);
        Self {
            dependents: vec![Vec::new(); binding_count],
            remaining_prereqs: Vec::with_capacity(binding_count),
            targets: Vec::with_capacity(binding_count),
            reached,
            joined_count: 1_usize,
            ready,
        }
    }

    /// Register one directed hyperedge `probe -> build` if both sides are non-constant and syntactically safe.
    fn try_add_hyperedge(
        &mut self,
        probe_syn: &BTreeSet<usize>,
        build_syn: &BTreeSet<usize>,
        probe_eff: &BTreeSet<usize>,
        build_eff: &BTreeSet<usize>,
    ) {
        if build_syn.len() != 1_usize || build_eff.len() != 1_usize {
            return;
        }
        let Some(&target) = build_syn.iter().next() else {
            return;
        };
        if !build_eff.contains(&target) || target >= self.dependents.len() {
            return;
        }
        if probe_syn.is_empty() || probe_eff.is_empty() {
            return;
        }
        let mut prereqs = BTreeSet::new();
        prereqs.extend(probe_syn.iter().copied());
        prereqs.extend(probe_eff.iter().copied());
        if prereqs.contains(&target)
            || prereqs
                .last()
                .is_none_or(|&max_binding| max_binding >= self.dependents.len())
        {
            return;
        }
        let edge_id = self.targets.len();
        let prereq_count = prereqs.len();
        for binding in prereqs {
            if let Some(dep_list) = self.dependents.get_mut(binding) {
                dep_list.push(edge_id);
            }
        }
        self.targets.push(target);
        self.remaining_prereqs.push(prereq_count);
    }

    /// Register both directions of one scalar equality pair into `self`.
    fn register_scalar_pair(&mut self, left: &CompareExpr, right: &CompareExpr) {
        if matches!(left, CompareExpr::Tuple(_)) || matches!(right, CompareExpr::Tuple(_)) {
            return;
        }
        let mut left_syn = BTreeSet::new();
        let mut right_syn = BTreeSet::new();
        syntactic_expr_bindings_bounded(left, usize::MAX, &mut left_syn);
        syntactic_expr_bindings_bounded(right, usize::MAX, &mut right_syn);

        let mut left_eff = BTreeSet::new();
        let mut right_eff = BTreeSet::new();
        effective_expr_bindings(left, &mut left_eff);
        effective_expr_bindings(right, &mut right_eff);

        self.try_add_hyperedge(&left_syn, &right_syn, &left_eff, &right_eff);
        self.try_add_hyperedge(&right_syn, &left_syn, &right_eff, &left_eff);
    }

    /// Register both directions of every element-wise pair in a tuple equality.
    fn register_tuple_pairs(&mut self, left_items: &[CompareExpr], right_items: &[CompareExpr]) {
        for (l_item, r_item) in left_items.iter().zip(right_items) {
            self.register_scalar_pair(l_item, r_item);
        }
    }

    /// Propagate reachability along all hyperedges depending on newly joined `binding`.
    fn advance_binding(&mut self, binding: usize) {
        let Some(edges) = self.dependents.get(binding) else {
            return;
        };
        for &edge_id in edges {
            let Some(rem) = self.remaining_prereqs.get_mut(edge_id) else {
                continue;
            };
            *rem = rem.saturating_sub(1_usize);
            if *rem != 0_usize {
                continue;
            }
            let Some(&target) = self.targets.get(edge_id) else {
                continue;
            };
            if let Some(state) = self.reached.get_mut(target)
                && *state == BindingReach::Unreached
            {
                *state = BindingReach::Reached;
                self.joined_count += 1_usize;
                self.ready.push(target);
            }
        }
    }
}

/// Validate that `clause` has a connected non-constant equi-join plan and valid correlated subqueries.
pub(crate) fn validate_compare_clause_joins(
    clause: &CompareClause,
) -> Result<(), ComparePlanError> {
    let binding_count = clause.bindings.len();
    if binding_count == 0_usize {
        return Err(ComparePlanError::InvalidExpression);
    }
    validate_all_subqueries(&clause.predicate, binding_count)?;
    if binding_count <= 1_usize {
        return Ok(());
    }
    let mut scratch = SubqueryScratch::new();
    scratch.populate_conjuncts(&clause.predicate);
    let conjuncts = scratch.conjuncts();
    let mut graph = JoinGraph::with_bindings(binding_count);
    for &conj in conjuncts {
        let ComparePredicate::Compare(comp) = conj else {
            continue;
        };
        if comp.comparison != Comparison::Equal {
            continue;
        }
        if let (CompareExpr::Tuple(left_items), CompareExpr::Tuple(right_items)) =
            (&comp.left, &comp.right)
        {
            if left_items.len() == right_items.len() {
                graph.register_tuple_pairs(left_items, right_items);
            }
        } else {
            graph.register_scalar_pair(&comp.left, &comp.right);
        }
    }
    while let Some(binding) = graph.ready.pop() {
        graph.advance_binding(binding);
    }
    if graph.joined_count == binding_count {
        Ok(())
    } else {
        Err(ComparePlanError::UnboundedJoin)
    }
}
