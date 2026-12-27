//! Iterative Stage-2 predicate lowering for `where` and correlated subqueries.

use super::super::errors::ComparePlanError;
use super::super::types::{CompareDistinct, CompareExpr, ComparePredicate};
use super::env::{
    CompareEnv, PreparedCount, finish_count_pred, finish_exists_pred, finish_not_exists_pred,
};
use super::expr::lower_comparison;
use crate::pattern_plan::types::Comparison;
use ryo_ryoql::pattern::types::{WrittenComparePredicate, WrittenOptionalPredicate};
use ryo_ryoql::query_tokens::types::WordText;

/// Worklist step for iterative post-order Stage-2 predicate lowering.
enum LowerPredWork<'a> {
    /// Descend into a `WrittenComparePredicate`.
    Visit(&'a WrittenComparePredicate),
    /// Descend into a `WrittenOptionalPredicate`.
    VisitOpt(&'a WrittenOptionalPredicate),
    /// Combine the top two lowered predicates into `And`.
    BuildAnd,
    /// Combine the top two lowered predicates into `Or`.
    BuildOr,
    /// Pop the inner binding and build a `NotExists` predicate.
    BuildNotExists(&'a WordText),
    /// Pop the inner binding and build an `Exists` predicate.
    BuildExists(&'a WordText),
    /// Pop the inner binding and build a `Count` predicate.
    BuildCount {
        /// Scanned relation name.
        relation: &'a WordText,
        /// Lowered distinct specification.
        distinct: CompareDistinct,
        /// Comparison operator against `rhs`.
        comparison: Comparison,
        /// Lowered numeric right-hand expression.
        rhs: CompareExpr,
    },
}

/// Iterative post-order lowerer for Stage-2 predicate trees.
struct PredLowerer<'a, 'b> {
    /// Active Stage-2 binding scope.
    env: &'a mut CompareEnv<'b>,
    /// Explicit traversal work stack.
    work: Vec<LowerPredWork<'a>>,
    /// Evaluated post-order predicate stack.
    results: Vec<ComparePredicate>,
}

impl<'a> PredLowerer<'a, '_> {
    /// Enqueue or lower one `WrittenComparePredicate` node.
    fn visit_pred(&mut self, cur: &'a WrittenComparePredicate) -> Result<(), ComparePlanError> {
        match cur {
            WrittenComparePredicate::And(lhs, rhs) => {
                self.work.push(LowerPredWork::BuildAnd);
                self.work.push(LowerPredWork::Visit(rhs));
                self.work.push(LowerPredWork::Visit(lhs));
            }
            WrittenComparePredicate::Or(lhs, rhs) => {
                self.work.push(LowerPredWork::BuildOr);
                self.work.push(LowerPredWork::Visit(rhs));
                self.work.push(LowerPredWork::Visit(lhs));
            }
            WrittenComparePredicate::Compare(comp) => {
                self.results
                    .push(ComparePredicate::Compare(lower_comparison(comp, self.env)?));
            }
            WrittenComparePredicate::NotExists { binding, predicate } => {
                self.env.push_subquery_binding(binding)?;
                self.work
                    .push(LowerPredWork::BuildNotExists(&binding.relation));
                self.work.push(LowerPredWork::VisitOpt(predicate));
            }
            WrittenComparePredicate::Exists { binding, predicate } => {
                self.env.push_subquery_binding(binding)?;
                self.work
                    .push(LowerPredWork::BuildExists(&binding.relation));
                self.work.push(LowerPredWork::VisitOpt(predicate));
            }
            WrittenComparePredicate::Count {
                binding,
                distinct,
                predicate,
                operator,
                rhs,
            } => {
                let PreparedCount {
                    relation,
                    distinct: lowered_distinct,
                    comparison,
                    rhs: lowered_rhs,
                } = self
                    .env
                    .prepare_count_predicate(binding, distinct, operator, rhs)?;
                self.work.push(LowerPredWork::BuildCount {
                    relation,
                    distinct: lowered_distinct,
                    comparison,
                    rhs: lowered_rhs,
                });
                self.work.push(LowerPredWork::VisitOpt(predicate));
            }
            WrittenComparePredicate::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            } => self.results.push(self.env.lower_cyclic_predicate(
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            )?),
        }
        Ok(())
    }
}

/// Lower an optional Stage-2 predicate tree iteratively.
pub(super) fn lower_opt_predicate(
    pred: &WrittenOptionalPredicate,
    env: &mut CompareEnv<'_>,
) -> Result<ComparePredicate, ComparePlanError> {
    let mut work = Vec::with_capacity(8_usize);
    work.push(LowerPredWork::VisitOpt(pred));
    let mut lowerer = PredLowerer {
        env,
        work,
        results: Vec::with_capacity(8_usize),
    };
    while let Some(step) = lowerer.work.pop() {
        match step {
            LowerPredWork::VisitOpt(WrittenOptionalPredicate::Unconditional) => {
                lowerer.results.push(ComparePredicate::True);
            }
            LowerPredWork::VisitOpt(WrittenOptionalPredicate::Predicate(inner)) => {
                lowerer.work.push(LowerPredWork::Visit(inner));
            }
            LowerPredWork::Visit(cur) => lowerer.visit_pred(cur)?,
            LowerPredWork::BuildAnd => {
                if let (Some(rhs), Some(lhs)) = (lowerer.results.pop(), lowerer.results.pop()) {
                    lowerer
                        .results
                        .push(ComparePredicate::And(Box::new(lhs), Box::new(rhs)));
                }
            }
            LowerPredWork::BuildOr => {
                if let (Some(rhs), Some(lhs)) = (lowerer.results.pop(), lowerer.results.pop()) {
                    lowerer
                        .results
                        .push(ComparePredicate::Or(Box::new(lhs), Box::new(rhs)));
                }
            }
            LowerPredWork::BuildNotExists(relation) => {
                drop(lowerer.env.bindings.pop());
                if let Some(lowered) = lowerer.results.pop() {
                    lowerer
                        .results
                        .push(finish_not_exists_pred(relation, lowered));
                }
            }
            LowerPredWork::BuildExists(relation) => {
                drop(lowerer.env.bindings.pop());
                if let Some(lowered) = lowerer.results.pop() {
                    lowerer.results.push(finish_exists_pred(relation, lowered));
                }
            }
            LowerPredWork::BuildCount {
                relation,
                distinct,
                comparison,
                rhs,
            } => {
                drop(lowerer.env.bindings.pop());
                if let Some(lowered) = lowerer.results.pop() {
                    lowerer.results.push(finish_count_pred(
                        relation, distinct, lowered, comparison, rhs,
                    ));
                }
            }
        }
    }
    lowerer
        .results
        .pop()
        .ok_or(ComparePlanError::InvalidExpression)
}
