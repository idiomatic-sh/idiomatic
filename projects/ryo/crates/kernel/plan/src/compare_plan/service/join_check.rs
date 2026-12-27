//! Algebraic normalization and Stage-2 Cartesian join connectivity validation.

mod canon;

use self::canon::{effective_expr_bindings_impl, syntactic_expr_bindings_bounded};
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

/// Collect all syntactic outer binding indices (`< limit`) inside `pred`.
fn syntactic_pred_bindings(pred: &ComparePredicate, limit: usize, out: &mut BTreeSet<usize>) {
    let mut stack = vec![pred];
    while let Some(cur) = stack.pop() {
        match cur {
            ComparePredicate::True => {}
            ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            ComparePredicate::Compare(comp) => {
                syntactic_expr_bindings_bounded(&comp.left, limit, out);
                syntactic_expr_bindings_bounded(&comp.right, limit, out);
            }
            ComparePredicate::NotExists { predicate, .. }
            | ComparePredicate::Exists { predicate, .. } => stack.push(predicate),
            ComparePredicate::Count { predicate, rhs, .. } => {
                stack.push(predicate);
                syntactic_expr_bindings_bounded(rhs, limit, out);
            }
            ComparePredicate::Cyclic {
                from_expr, to_expr, ..
            } => {
                syntactic_expr_bindings_bounded(from_expr, limit, out);
                syntactic_expr_bindings_bounded(to_expr, limit, out);
            }
        }
    }
}

/// Flatten top-level `And` conjuncts into `out` preserving left-to-right order.
fn flatten_conjuncts<'a>(pred: &'a ComparePredicate, out: &mut Vec<&'a ComparePredicate>) {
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
            | ComparePredicate::Cyclic { .. } => out.push(cur),
        }
    }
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

/// Test whether a top-level conjunct connects `joined` to `next_binding` via a non-constant equi-join key.
fn conjunct_connects(
    pred: &ComparePredicate,
    joined: &BTreeSet<usize>,
    next_binding: usize,
) -> JoinVerdict {
    let ComparePredicate::Compare(comp) = pred else {
        return JoinVerdict::No;
    };
    if comp.comparison != Comparison::Equal {
        return JoinVerdict::No;
    }
    if let (CompareExpr::Tuple(left_items), CompareExpr::Tuple(right_items)) =
        (&comp.left, &comp.right)
    {
        if left_items.len() != right_items.len() {
            return JoinVerdict::No;
        }
        let any_key = left_items.iter().zip(right_items).any(|(l_item, r_item)| {
            match_scalar_equi_pair(l_item, r_item, joined, next_binding) != ScalarEquiDir::None
        });
        return if any_key {
            JoinVerdict::Yes
        } else {
            JoinVerdict::No
        };
    }
    if match_scalar_equi_pair(&comp.left, &comp.right, joined, next_binding) == ScalarEquiDir::None
    {
        JoinVerdict::No
    } else {
        JoinVerdict::Yes
    }
}

/// Validate one correlated subquery predicate reusing scratch buffers.
fn validate_one_subquery<'a>(
    predicate: &'a ComparePredicate,
    outer_bindings: usize,
    conjuncts: &mut Vec<&'a ComparePredicate>,
    outer_refs: &mut BTreeSet<usize>,
) -> Result<(), ComparePlanError> {
    conjuncts.clear();
    flatten_conjuncts(predicate, conjuncts);
    let inner_binding = outer_bindings;
    let outer_set: BTreeSet<usize> = (0_usize..outer_bindings).collect();
    let mut references_outer = JoinVerdict::No;
    let mut has_equi_key = JoinVerdict::No;

    for &conj in &*conjuncts {
        outer_refs.clear();
        syntactic_pred_bindings(conj, outer_bindings, outer_refs);
        if outer_refs.is_empty() {
            continue;
        }
        references_outer = JoinVerdict::Yes;
        if conjunct_connects(conj, &outer_set, inner_binding) == JoinVerdict::Yes {
            has_equi_key = JoinVerdict::Yes;
        }
    }
    if references_outer == JoinVerdict::Yes && has_equi_key == JoinVerdict::No {
        return Err(ComparePlanError::UnboundedJoin);
    }
    Ok(())
}

/// Validate all nested subqueries (`Exists`, `NotExists`, `Count`) iteratively inside `root`.
fn validate_all_subqueries(
    root: &ComparePredicate,
    root_bindings: usize,
) -> Result<(), ComparePlanError> {
    let mut stack = vec![(root, root_bindings)];
    let mut subqueries = Vec::new();
    while let Some((cur, outer_bindings)) = stack.pop() {
        match cur {
            ComparePredicate::True
            | ComparePredicate::Compare(_)
            | ComparePredicate::Cyclic { .. } => {}
            ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                stack.push((rhs, outer_bindings));
                stack.push((lhs, outer_bindings));
            }
            ComparePredicate::NotExists { predicate, .. }
            | ComparePredicate::Exists { predicate, .. }
            | ComparePredicate::Count { predicate, .. } => {
                subqueries.push((predicate, outer_bindings));
                stack.push((predicate, outer_bindings + 1_usize));
            }
        }
    }
    let mut conjuncts = Vec::new();
    let mut outer_refs = BTreeSet::new();
    for (sub_pred, outer_bindings) in subqueries {
        validate_one_subquery(sub_pred, outer_bindings, &mut conjuncts, &mut outer_refs)?;
    }
    Ok(())
}

/// Directed hypergraph encoding `probe_bindings -> target_binding` equi-join dependencies.
struct JoinGraph {
    /// For each binding `u`, hyperedge indices that require `u` in their probe set.
    dependents: Vec<Vec<usize>>,
    /// Number of unjoined prerequisite bindings remaining for each hyperedge.
    remaining_prereqs: Vec<usize>,
    /// Target binding unlocked once `remaining_prereqs[edge_id]` reaches zero.
    targets: Vec<usize>,
}

/// Register one directed hyperedge `probe -> build` if both sides are non-constant and syntactically safe.
fn try_add_hyperedge(
    probe_syn: &BTreeSet<usize>,
    build_syn: &BTreeSet<usize>,
    probe_eff: &BTreeSet<usize>,
    build_eff: &BTreeSet<usize>,
    graph: &mut JoinGraph,
) {
    if build_syn.len() != 1_usize || build_eff.len() != 1_usize {
        return;
    }
    let Some(&target) = build_syn.iter().next() else {
        return;
    };
    if !build_eff.contains(&target) || target >= graph.dependents.len() {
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
            .is_none_or(|&max_binding| max_binding >= graph.dependents.len())
    {
        return;
    }
    let edge_id = graph.targets.len();
    let prereq_count = prereqs.len();
    for binding in prereqs {
        if let Some(dep_list) = graph.dependents.get_mut(binding) {
            dep_list.push(edge_id);
        }
    }
    graph.targets.push(target);
    graph.remaining_prereqs.push(prereq_count);
}

/// Register both directions of one scalar equality pair into `graph`.
fn register_scalar_pair(left: &CompareExpr, right: &CompareExpr, graph: &mut JoinGraph) {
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

    try_add_hyperedge(&left_syn, &right_syn, &left_eff, &right_eff, graph);
    try_add_hyperedge(&right_syn, &left_syn, &right_eff, &left_eff, graph);
}

/// Register element-wise pairs from an equality between two equal-arity tuples.
fn register_tuple_pairs(
    left_items: &[CompareExpr],
    right_items: &[CompareExpr],
    graph: &mut JoinGraph,
) {
    for (l_item, r_item) in left_items.iter().zip(right_items) {
        register_scalar_pair(l_item, r_item, graph);
    }
}

/// Register any non-constant equi-join hyperedges contributed by `pred`.
fn register_conjunct_edges(pred: &ComparePredicate, graph: &mut JoinGraph) {
    let ComparePredicate::Compare(comp) = pred else {
        return;
    };
    if comp.comparison != Comparison::Equal {
        return;
    }
    if let (CompareExpr::Tuple(left_items), CompareExpr::Tuple(right_items)) =
        (&comp.left, &comp.right)
    {
        if left_items.len() == right_items.len() {
            register_tuple_pairs(left_items, right_items, graph);
        }
        return;
    }
    register_scalar_pair(&comp.left, &comp.right, graph);
}

/// Propagate reachability along all hyperedges depending on newly joined `binding`.
fn advance_binding_edges(
    binding: usize,
    graph: &mut JoinGraph,
    reached: &mut [BindingReach],
    joined_count: &mut usize,
    ready: &mut Vec<usize>,
) {
    let Some(edges) = graph.dependents.get(binding) else {
        return;
    };
    for &edge_id in edges {
        let Some(rem) = graph.remaining_prereqs.get_mut(edge_id) else {
            continue;
        };
        *rem = rem.saturating_sub(1_usize);
        if *rem != 0_usize {
            continue;
        }
        let Some(&target) = graph.targets.get(edge_id) else {
            continue;
        };
        if let Some(state) = reached.get_mut(target)
            && *state == BindingReach::Unreached
        {
            *state = BindingReach::Reached;
            *joined_count += 1_usize;
            ready.push(target);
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
    let mut conjuncts = Vec::new();
    flatten_conjuncts(&clause.predicate, &mut conjuncts);
    let mut graph = JoinGraph {
        dependents: vec![Vec::new(); binding_count],
        remaining_prereqs: Vec::new(),
        targets: Vec::new(),
    };
    for conj in conjuncts {
        register_conjunct_edges(conj, &mut graph);
    }
    let mut reached = vec![BindingReach::Unreached; binding_count];
    if let Some(first) = reached.first_mut() {
        *first = BindingReach::Reached;
    }
    let mut joined_count = 1_usize;
    let mut ready = vec![0_usize];
    while let Some(binding) = ready.pop() {
        advance_binding_edges(
            binding,
            &mut graph,
            &mut reached,
            &mut joined_count,
            &mut ready,
        );
    }
    if joined_count == binding_count {
        Ok(())
    } else {
        Err(ComparePlanError::UnboundedJoin)
    }
}
