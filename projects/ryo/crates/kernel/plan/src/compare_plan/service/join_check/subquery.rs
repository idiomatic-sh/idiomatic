//! Correlated subquery equi-join validation and conjunct flattening for Stage-2 predicates.

use super::super::super::errors::ComparePlanError;
use super::super::super::types::{CompareExpr, ComparePredicate};
use super::canon::syntactic_expr_bindings_bounded;
use super::{JoinVerdict, ScalarEquiDir, match_scalar_equi_pair};
use crate::pattern_plan::types::Comparison;
use std::collections::BTreeSet;

/// Reusable scratch buffers for iterative predicate flattening and correlated subquery checks.
pub(super) struct SubqueryScratch<'a> {
    /// Flattened top-level `And` conjuncts of the current predicate.
    conjuncts: Vec<&'a ComparePredicate>,
    /// Reusable traversal stack for flattening and binding collection.
    pred_stack: Vec<&'a ComparePredicate>,
}

impl<'a> SubqueryScratch<'a> {
    /// Create empty pre-sized scratch buffers.
    pub(super) fn new() -> Self {
        Self {
            conjuncts: Vec::with_capacity(8_usize),
            pred_stack: Vec::with_capacity(8_usize),
        }
    }

    /// Flatten top-level `And` conjuncts of `pred` into `self.conjuncts` in left-to-right order.
    pub(super) fn populate_conjuncts(&mut self, pred: &'a ComparePredicate) {
        self.conjuncts.clear();
        self.conjuncts.shrink_to(64_usize);
        self.pred_stack.clear();
        self.pred_stack.shrink_to(64_usize);
        self.pred_stack.push(pred);
        while let Some(cur) = self.pred_stack.pop() {
            match cur {
                ComparePredicate::True => {}
                ComparePredicate::And(lhs, rhs) => {
                    self.pred_stack.push(rhs);
                    self.pred_stack.push(lhs);
                }
                ComparePredicate::Or(..)
                | ComparePredicate::Compare(_)
                | ComparePredicate::NotExists { .. }
                | ComparePredicate::Exists { .. }
                | ComparePredicate::Count { .. }
                | ComparePredicate::Cyclic { .. } => self.conjuncts.push(cur),
            }
        }
    }

    /// Borrow the flattened top-level conjuncts.
    pub(super) fn conjuncts(&self) -> &[&'a ComparePredicate] {
        &self.conjuncts
    }

    /// Collect all syntactic outer binding indices (`< limit`) inside `pred`.
    fn collect_outer_refs(&mut self, pred: &'a ComparePredicate, limit: usize) -> BTreeSet<usize> {
        let mut outer_refs = BTreeSet::new();
        self.pred_stack.clear();
        self.pred_stack.shrink_to(64_usize);
        self.pred_stack.push(pred);
        while let Some(cur) = self.pred_stack.pop() {
            match cur {
                ComparePredicate::True => {}
                ComparePredicate::And(lhs, rhs) | ComparePredicate::Or(lhs, rhs) => {
                    self.pred_stack.push(rhs);
                    self.pred_stack.push(lhs);
                }
                ComparePredicate::Compare(comp) => {
                    syntactic_expr_bindings_bounded(&comp.left, limit, &mut outer_refs);
                    syntactic_expr_bindings_bounded(&comp.right, limit, &mut outer_refs);
                }
                ComparePredicate::NotExists { predicate, .. }
                | ComparePredicate::Exists { predicate, .. } => self.pred_stack.push(predicate),
                ComparePredicate::Count { predicate, rhs, .. } => {
                    self.pred_stack.push(predicate);
                    syntactic_expr_bindings_bounded(rhs, limit, &mut outer_refs);
                }
                ComparePredicate::Cyclic {
                    from_expr, to_expr, ..
                } => {
                    syntactic_expr_bindings_bounded(from_expr, limit, &mut outer_refs);
                    syntactic_expr_bindings_bounded(to_expr, limit, &mut outer_refs);
                }
            }
        }
        outer_refs
    }
    /// Validate all flattened conjuncts for one correlated subquery against `outer_set`.
    fn check_subquery_conjuncts(
        &mut self,
        outer_bindings: usize,
        outer_set: &BTreeSet<usize>,
    ) -> Result<(), ComparePlanError> {
        let inner_binding = outer_bindings;
        let mut references_outer = JoinVerdict::No;
        let mut has_equi_key = JoinVerdict::No;
        for idx in 0_usize..self.conjuncts.len() {
            let Some(&conj) = self.conjuncts.get(idx) else {
                break;
            };
            let outer_refs = self.collect_outer_refs(conj, outer_bindings);
            if outer_refs.is_empty() {
                continue;
            }
            references_outer = JoinVerdict::Yes;
            if conjunct_connects(conj, outer_set, inner_binding) == JoinVerdict::Yes {
                has_equi_key = JoinVerdict::Yes;
            }
        }
        if references_outer == JoinVerdict::Yes && has_equi_key == JoinVerdict::No {
            return Err(ComparePlanError::UnboundedJoin);
        }
        Ok(())
    }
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
        for (l_item, r_item) in left_items.iter().zip(right_items) {
            if match_scalar_equi_pair(l_item, r_item, joined, next_binding) != ScalarEquiDir::None {
                return JoinVerdict::Yes;
            }
        }
        return JoinVerdict::No;
    }
    if match_scalar_equi_pair(&comp.left, &comp.right, joined, next_binding) == ScalarEquiDir::None
    {
        JoinVerdict::No
    } else {
        JoinVerdict::Yes
    }
}

/// Validate all nested subqueries (`Exists`, `NotExists`, `Count`) iteratively inside `root`.
pub(super) fn validate_all_subqueries(
    root: &ComparePredicate,
    root_bindings: usize,
) -> Result<(), ComparePlanError> {
    let mut stack = Vec::with_capacity(8_usize);
    stack.push((root, root_bindings));
    let mut subqueries = Vec::with_capacity(4_usize);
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
                subqueries.push((predicate.as_ref(), outer_bindings));
                stack.push((predicate, outer_bindings + 1_usize));
            }
        }
    }
    let mut scratch = SubqueryScratch::new();
    for (sub_pred, outer_bindings) in subqueries {
        scratch.populate_conjuncts(sub_pred);
        let outer_set: BTreeSet<usize> = (0_usize..outer_bindings).collect();
        scratch.check_subquery_conjuncts(outer_bindings, &outer_set)?;
    }
    Ok(())
}
