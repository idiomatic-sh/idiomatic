//! Iterative parameter substitution for Stage-2 `WrittenOptionalPredicate` trees.

use super::super::errors::ComparePlanError;
use super::leaf::BoundParams;
use super::value::{
    finish_sub_count_pred, finish_sub_exists, finish_sub_not_exists, sub_comparison,
    sub_cyclic_pred,
};
use ryo_ryoql::pattern::types::{
    WrittenCompareBinding, WrittenComparePredicate, WrittenDistinctSpec, WrittenOptionalPredicate,
    WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;

/// Worklist step for iterative post-order Stage-2 predicate substitution.
enum SubPredWork<'a> {
    /// Descend into a `WrittenComparePredicate`.
    Visit(&'a WrittenComparePredicate),
    /// Descend into a `WrittenOptionalPredicate`.
    VisitOpt(&'a WrittenOptionalPredicate),
    /// Combine the top two predicates into an `And`.
    BuildAnd,
    /// Combine the top two predicates into an `Or`.
    BuildOr,
    /// Wrap the top predicate into `WrittenOptionalPredicate::Predicate`.
    BuildOptPredicate,
    /// Build a `NotExists` predicate from the top optional predicate.
    BuildNotExists(&'a WrittenCompareBinding),
    /// Build an `Exists` predicate from the top optional predicate.
    BuildExists(&'a WrittenCompareBinding),
    /// Build a `Count` predicate from the top optional predicate.
    BuildCount {
        /// Correlated binding header.
        binding: &'a WrittenCompareBinding,
        /// Distinct specification.
        distinct: &'a WrittenDistinctSpec,
        /// Numeric comparison operator.
        operator: &'a WordText,
        /// Right-hand numeric expression.
        rhs: &'a WrittenValue,
    },
}

/// Iterative post-order substituter for Stage-2 predicate trees.
struct PredSubst<'a> {
    /// Explicit traversal work stack.
    work: Vec<SubPredWork<'a>>,
    /// Evaluated post-order predicate stack.
    preds: Vec<WrittenComparePredicate>,
    /// Evaluated post-order optional predicate stack.
    opt_preds: Vec<WrittenOptionalPredicate>,
}

impl<'a> PredSubst<'a> {
    /// Enqueue or substitute one `WrittenComparePredicate` node.
    fn visit_pred(
        &mut self,
        cur: &'a WrittenComparePredicate,
        env: &BoundParams<'_>,
    ) -> Result<(), ComparePlanError> {
        match cur {
            WrittenComparePredicate::And(lhs, rhs) => {
                self.work.push(SubPredWork::BuildAnd);
                self.work.push(SubPredWork::Visit(rhs));
                self.work.push(SubPredWork::Visit(lhs));
            }
            WrittenComparePredicate::Or(lhs, rhs) => {
                self.work.push(SubPredWork::BuildOr);
                self.work.push(SubPredWork::Visit(rhs));
                self.work.push(SubPredWork::Visit(lhs));
            }
            WrittenComparePredicate::Compare(comp) => {
                self.preds
                    .push(WrittenComparePredicate::Compare(sub_comparison(comp, env)?));
            }
            WrittenComparePredicate::NotExists { binding, predicate } => {
                self.work.push(SubPredWork::BuildNotExists(binding));
                self.work.push(SubPredWork::VisitOpt(predicate));
            }
            WrittenComparePredicate::Exists { binding, predicate } => {
                self.work.push(SubPredWork::BuildExists(binding));
                self.work.push(SubPredWork::VisitOpt(predicate));
            }
            WrittenComparePredicate::Count {
                binding,
                distinct,
                predicate,
                operator,
                rhs,
            } => {
                self.work.push(SubPredWork::BuildCount {
                    binding,
                    distinct,
                    operator,
                    rhs,
                });
                self.work.push(SubPredWork::VisitOpt(predicate));
            }
            WrittenComparePredicate::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            } => self.preds.push(sub_cyclic_pred(
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
                env,
            )?),
        }
        Ok(())
    }
}

/// Substitute parameters iteratively inside an optional Stage-2 predicate tree.
pub(super) fn sub_opt_pred(
    pred: &WrittenOptionalPredicate,
    env: &BoundParams<'_>,
) -> Result<WrittenOptionalPredicate, ComparePlanError> {
    let mut work = Vec::with_capacity(8_usize);
    work.push(SubPredWork::VisitOpt(pred));
    let mut subst = PredSubst {
        work,
        preds: Vec::with_capacity(8_usize),
        opt_preds: Vec::with_capacity(4_usize),
    };
    while let Some(step) = subst.work.pop() {
        match step {
            SubPredWork::VisitOpt(WrittenOptionalPredicate::Unconditional) => {
                subst
                    .opt_preds
                    .push(WrittenOptionalPredicate::Unconditional);
            }
            SubPredWork::VisitOpt(WrittenOptionalPredicate::Predicate(inner)) => {
                subst.work.push(SubPredWork::BuildOptPredicate);
                subst.work.push(SubPredWork::Visit(inner));
            }
            SubPredWork::BuildOptPredicate => {
                if let Some(inner) = subst.preds.pop() {
                    subst
                        .opt_preds
                        .push(WrittenOptionalPredicate::Predicate(Box::new(inner)));
                }
            }
            SubPredWork::Visit(cur) => subst.visit_pred(cur, env)?,
            SubPredWork::BuildAnd => {
                if let (Some(rhs), Some(lhs)) = (subst.preds.pop(), subst.preds.pop()) {
                    subst
                        .preds
                        .push(WrittenComparePredicate::And(Box::new(lhs), Box::new(rhs)));
                }
            }
            SubPredWork::BuildOr => {
                if let (Some(rhs), Some(lhs)) = (subst.preds.pop(), subst.preds.pop()) {
                    subst
                        .preds
                        .push(WrittenComparePredicate::Or(Box::new(lhs), Box::new(rhs)));
                }
            }
            SubPredWork::BuildNotExists(binding) => {
                if let Some(predicate) = subst.opt_preds.pop() {
                    subst.preds.push(finish_sub_not_exists(binding, predicate));
                }
            }
            SubPredWork::BuildExists(binding) => {
                if let Some(predicate) = subst.opt_preds.pop() {
                    subst.preds.push(finish_sub_exists(binding, predicate));
                }
            }
            SubPredWork::BuildCount {
                binding,
                distinct,
                operator,
                rhs,
            } => {
                if let Some(predicate) = subst.opt_preds.pop() {
                    subst.preds.push(finish_sub_count_pred(
                        binding, distinct, predicate, operator, rhs, env,
                    )?);
                }
            }
        }
    }
    subst
        .opt_preds
        .pop()
        .ok_or(ComparePlanError::InvalidExpression)
}
