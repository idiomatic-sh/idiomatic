//! Stage-2 `CompareClause` join hypergraph connectivity and correlated subquery validation.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{
    CompareClause, CompareExpr, ComparePredicate, ScalarEquiDir,
};
use super::super::schema::JoinEdgeId;
use super::super::types::{BindingReach, JoinGraph, JoinVerdict, SubqueryWork, TupleExprPair};
use super::join_canon;
use crate::pattern_plan::types::Comparison;
use ryo_relations::table::types::Count;
use std::collections::BTreeSet;

/// Collect all syntactic outer binding indices (`< limit`) referenced anywhere inside `pred`.
fn collect_outer_refs(pred: &ComparePredicate, limit: Count) -> BTreeSet<Count> {
    let mut outer_refs = BTreeSet::new();
    let mut pred_stack = vec![pred];
    while let Some(cur) = pred_stack.pop() {
        match cur {
            ComparePredicate::True => {}
            ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                pred_stack.push(rhs);
                pred_stack.push(lhs);
            }
            ComparePredicate::Compare(comp) => {
                join_canon::collect_syntactic_bindings(&comp.left_expr, limit, &mut outer_refs);
                join_canon::collect_syntactic_bindings(&comp.right_expr, limit, &mut outer_refs);
            }
            ComparePredicate::NotExists { predicate, .. }
            | ComparePredicate::Exists { predicate, .. } => pred_stack.push(predicate),
            ComparePredicate::Count { predicate, rhs, .. } => {
                pred_stack.push(predicate);
                join_canon::collect_syntactic_bindings(rhs, limit, &mut outer_refs);
            }
            ComparePredicate::Cyclic {
                from_expr, to_expr, ..
            } => {
                join_canon::collect_syntactic_bindings(from_expr, limit, &mut outer_refs);
                join_canon::collect_syntactic_bindings(to_expr, limit, &mut outer_refs);
            }
            ComparePredicate::ReachableCount { from_expr, rhs, .. } => {
                join_canon::collect_syntactic_bindings(from_expr, limit, &mut outer_refs);
                join_canon::collect_syntactic_bindings(rhs, limit, &mut outer_refs);
            }
        }
    }
    outer_refs
}

/// Test whether one top-level conjunct connects `joined` to `next_binding`.
fn conjunct_connects(
    pred: &ComparePredicate,
    joined: &BTreeSet<Count>,
    next_binding: Count,
) -> JoinVerdict {
    let ComparePredicate::Compare(comp) = pred else {
        return JoinVerdict::No;
    };
    if comp.operator != Comparison::Equal {
        return JoinVerdict::No;
    }
    if let (CompareExpr::Tuple(left_items), CompareExpr::Tuple(right_items)) =
        (&comp.left_expr, &comp.right_expr)
    {
        if left_items.len() != right_items.len() {
            return JoinVerdict::No;
        }
        for (l_item, r_item) in left_items.iter().zip(right_items) {
            if join_canon::classify_scalar_equi_pair(l_item, r_item, joined, next_binding)
                != ScalarEquiDir::None
            {
                return JoinVerdict::Yes;
            }
        }
        return JoinVerdict::No;
    }
    if join_canon::classify_scalar_equi_pair(
        &comp.left_expr,
        &comp.right_expr,
        joined,
        next_binding,
    ) == ScalarEquiDir::None
    {
        JoinVerdict::No
    } else {
        JoinVerdict::Yes
    }
}

/// Initialize a `JoinGraph` seeded at binding `0`.
fn init_join_graph(binding_count: Count) -> JoinGraph {
    let mut reached = vec![BindingReach::Unreached; binding_count.0];
    if let Some(first) = reached.first_mut() {
        *first = BindingReach::Reached;
    }
    let mut ready = Vec::with_capacity(binding_count.0);
    ready.push(Count::ZERO);
    JoinGraph {
        dependents: vec![Vec::new(); binding_count.0],
        remaining_prereqs: Vec::with_capacity(binding_count.0),
        targets: Vec::with_capacity(binding_count.0),
        reached,
        joined_count: Count(1_usize),
        ready,
    }
}

impl JoinGraph {
    /// Register one directed hyperedge `probe -> build` if valid.
    fn add_hyperedge(
        &mut self,
        probe_syn: &BTreeSet<Count>,
        build_syn: &BTreeSet<Count>,
        probe_eff: &BTreeSet<Count>,
        build_eff: &BTreeSet<Count>,
    ) {
        if build_syn.len() != 1_usize || build_eff.len() != 1_usize {
            return;
        }
        let Some(&target) = build_syn.iter().next() else {
            return;
        };
        if !build_eff.contains(&target) || target.0 >= self.dependents.len() {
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
                .is_none_or(|max_binding| max_binding.0 >= self.dependents.len())
        {
            return;
        }
        let edge_id = JoinEdgeId(self.targets.len());
        let prereq_count = Count(prereqs.len());
        for binding in prereqs {
            if let Some(dep_list) = self.dependents.get_mut(binding.0) {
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
        join_canon::collect_syntactic_bindings(left, Count(usize::MAX), &mut left_syn);
        join_canon::collect_syntactic_bindings(right, Count(usize::MAX), &mut right_syn);
        let left_eff = join_canon::effective_expr_bindings(left);
        let right_eff = join_canon::effective_expr_bindings(right);
        self.add_hyperedge(&left_syn, &right_syn, &left_eff, &right_eff);
        self.add_hyperedge(&right_syn, &left_syn, &right_eff, &left_eff);
    }

    /// Propagate reachability along all outgoing hyperedges of `binding`.
    fn advance_binding(&mut self, binding: Count) {
        let Some(edges) = self.dependents.get(binding.0) else {
            return;
        };
        for &edge_id in edges {
            let Some(rem) = self.remaining_prereqs.get_mut(edge_id.0) else {
                continue;
            };
            rem.0 = rem.0.saturating_sub(1_usize);
            if rem.0 != 0_usize {
                continue;
            }
            let Some(&target) = self.targets.get(edge_id.0) else {
                continue;
            };
            if let Some(state) = self.reached.get_mut(target.0)
                && *state == BindingReach::Unreached
            {
                *state = BindingReach::Reached;
                self.joined_count.0 += 1_usize;
                self.ready.push(target);
            }
        }
    }
}

/// Validate that one correlated subquery predicate has an equi-join key whenever it references outer bindings.
fn validate_subquery(
    sub_pred: &ComparePredicate,
    outer_bindings: Count,
) -> Result<(), ComparePlanError> {
    let conjuncts = join_canon::flatten_conjuncts(sub_pred);
    let outer_set: BTreeSet<Count> = (0_usize..outer_bindings.0).map(Count).collect();
    let inner_binding = outer_bindings;
    let mut references_outer = JoinVerdict::No;
    let mut has_equi_key = JoinVerdict::No;
    for &conj in &conjuncts {
        let outer_refs = collect_outer_refs(conj, outer_bindings);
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

/// Verify that one Stage-2 `CompareClause` has a connected non-constant equi-join plan and valid subqueries.
pub(super) fn validate_compare_joins(clause: &CompareClause) -> Result<(), ComparePlanError> {
    let binding_count = Count(clause.bindings.len());
    if binding_count.0 == 0_usize {
        return Err(ComparePlanError::InvalidExpression);
    }
    let mut stack = Vec::with_capacity(8_usize);
    stack.push(SubqueryWork {
        predicate: &clause.predicate,
        outer_bindings: binding_count,
    });
    let mut subqueries = Vec::with_capacity(4_usize);
    while let Some(item) = stack.pop() {
        match item.predicate {
            ComparePredicate::True
            | ComparePredicate::Compare(_)
            | ComparePredicate::Cyclic { .. }
            | ComparePredicate::ReachableCount { .. } => {}
            ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                stack.push(SubqueryWork {
                    predicate: rhs,
                    outer_bindings: item.outer_bindings,
                });
                stack.push(SubqueryWork {
                    predicate: lhs,
                    outer_bindings: item.outer_bindings,
                });
            }
            ComparePredicate::NotExists { predicate, .. }
            | ComparePredicate::Exists { predicate, .. }
            | ComparePredicate::Count { predicate, .. } => {
                subqueries.push(SubqueryWork {
                    predicate: predicate.as_ref(),
                    outer_bindings: item.outer_bindings,
                });
                stack.push(SubqueryWork {
                    predicate,
                    outer_bindings: Count(item.outer_bindings.0 + 1_usize),
                });
            }
        }
    }
    for sub in subqueries {
        validate_subquery(sub.predicate, sub.outer_bindings)?;
    }
    if binding_count.0 <= 1_usize {
        return Ok(());
    }
    let conjuncts = join_canon::flatten_conjuncts(&clause.predicate);
    let mut pairs: Vec<TupleExprPair<'_>> = Vec::with_capacity(conjuncts.len());
    for &conj in &conjuncts {
        if let ComparePredicate::Compare(comp) = conj
            && comp.operator == Comparison::Equal
        {
            if let (CompareExpr::Tuple(left_items), CompareExpr::Tuple(right_items)) =
                (&comp.left_expr, &comp.right_expr)
            {
                if left_items.len() == right_items.len() {
                    pairs.extend(
                        left_items
                            .iter()
                            .zip(right_items)
                            .map(|(left, right)| TupleExprPair { left, right }),
                    );
                }
            } else {
                pairs.push(TupleExprPair {
                    left: &comp.left_expr,
                    right: &comp.right_expr,
                });
            }
        }
    }
    let mut graph = init_join_graph(binding_count);
    for pair in pairs {
        graph.register_scalar_pair(pair.left, pair.right);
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
