//! Iterative Stage-2 predicate lowering for `where` and correlated subqueries.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::ComparePredicate;
use super::super::constants::EMPTY_TEXT;
use super::super::types::{BoundCompareAlias, CompareEnv, LowerPredState, LowerPredWork};
use super::{lower_expr, lower_leaf};
use ryo_relations::cells::types::Integer;
use ryo_ryoql::pattern::types::{
    WrittenCompareBinding, WrittenComparePredicate, WrittenComparison, WrittenDistinctSpec,
    WrittenOptionalPredicate, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::mem;

/// Construct a zero-allocation sentinel `WrittenComparePredicate` for moving out of `Drop` boxes.
fn empty_pred() -> WrittenComparePredicate {
    WrittenComparePredicate::Compare(WrittenComparison {
        left: WrittenValue::Number(Integer::from(0_i64)),
        operator: WordText::from(EMPTY_TEXT),
        right: WrittenValue::Number(Integer::from(0_i64)),
    })
}

/// Construct a zero-allocation sentinel `WrittenCompareBinding` for moving out of `Drop` nodes.
fn empty_binding() -> WrittenCompareBinding {
    WrittenCompareBinding {
        alias: WordText::from(EMPTY_TEXT),
        relation: WordText::from(EMPTY_TEXT),
    }
}

impl LowerPredState {
    /// Expand one owned `WrittenComparePredicate` node onto the post-order stacks.
    fn visit_node(
        &mut self,
        mut cur: WrittenComparePredicate,
        env: &mut CompareEnv<'_>,
    ) -> Result<(), ComparePlanError> {
        match &mut cur {
            WrittenComparePredicate::And(lhs, rhs) => {
                let taken_lhs = mem::replace(&mut **lhs, empty_pred());
                let taken_rhs = mem::replace(&mut **rhs, empty_pred());
                self.work.push(LowerPredWork::BuildAnd);
                self.work.push(LowerPredWork::Visit(taken_rhs));
                self.work.push(LowerPredWork::Visit(taken_lhs));
            }
            WrittenComparePredicate::Or(lhs, rhs) => {
                let taken_lhs = mem::replace(&mut **lhs, empty_pred());
                let taken_rhs = mem::replace(&mut **rhs, empty_pred());
                self.work.push(LowerPredWork::BuildOr);
                self.work.push(LowerPredWork::Visit(taken_rhs));
                self.work.push(LowerPredWork::Visit(taken_lhs));
            }
            WrittenComparePredicate::Compare(comp) => {
                let taken = mem::replace(
                    comp,
                    WrittenComparison {
                        left: WrittenValue::Number(Integer::from(0_i64)),
                        operator: WordText::from(EMPTY_TEXT),
                        right: WrittenValue::Number(Integer::from(0_i64)),
                    },
                );
                self.results
                    .push(ComparePredicate::Compare(lower_expr::lower_comparison(
                        taken, env,
                    )?));
            }
            WrittenComparePredicate::NotExists { binding, predicate } => {
                let taken_binding = mem::replace(binding, empty_binding());
                let taken_pred = mem::replace(predicate, WrittenOptionalPredicate::Unconditional);
                let schema = lower_leaf::resolve_relation(env, &taken_binding.relation)?;
                env.bindings.push(BoundCompareAlias {
                    alias: taken_binding.alias,
                    schema,
                });
                self.work
                    .push(LowerPredWork::BuildNotExists(taken_binding.relation));
                self.work.push(LowerPredWork::VisitOpt(taken_pred));
            }
            WrittenComparePredicate::Exists { binding, predicate } => {
                let taken_binding = mem::replace(binding, empty_binding());
                let taken_pred = mem::replace(predicate, WrittenOptionalPredicate::Unconditional);
                let schema = lower_leaf::resolve_relation(env, &taken_binding.relation)?;
                env.bindings.push(BoundCompareAlias {
                    alias: taken_binding.alias,
                    schema,
                });
                self.work
                    .push(LowerPredWork::BuildExists(taken_binding.relation));
                self.work.push(LowerPredWork::VisitOpt(taken_pred));
            }
            WrittenComparePredicate::Count {
                binding,
                distinct,
                predicate,
                operator,
                rhs,
            } => {
                let taken_binding = mem::replace(binding, empty_binding());
                let taken_distinct = mem::replace(distinct, WrittenDistinctSpec::AllRows);
                let taken_pred = mem::replace(predicate, WrittenOptionalPredicate::Unconditional);
                let taken_op = mem::replace(operator, WordText::from(EMPTY_TEXT));
                let taken_rhs = mem::replace(rhs, WrittenValue::Number(Integer::from(0_i64)));
                let prepared = lower_expr::prepare_count(
                    env,
                    taken_binding,
                    taken_distinct,
                    &taken_op,
                    taken_rhs,
                )?;
                self.work
                    .push(LowerPredWork::BuildCount(Box::new(prepared)));
                self.work.push(LowerPredWork::VisitOpt(taken_pred));
            }
            WrittenComparePredicate::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            } => {
                let taken_rel = mem::replace(edge_relation, WordText::from(EMPTY_TEXT));
                let taken_src = mem::replace(src_column, WordText::from(EMPTY_TEXT));
                let taken_dst = mem::replace(dst_column, WordText::from(EMPTY_TEXT));
                let taken_from =
                    mem::replace(from_expr, WrittenValue::Number(Integer::from(0_i64)));
                let taken_to = mem::replace(to_expr, WrittenValue::Number(Integer::from(0_i64)));
                self.results.push(lower_expr::lower_cyclic_pred(
                    env, taken_rel, &taken_src, &taken_dst, taken_from, taken_to,
                )?);
            }
        }
        Ok(())
    }
}

/// Iteratively lower an owned optional written Stage-2 predicate tree.
pub(super) fn lower_opt_predicate(
    pred: WrittenOptionalPredicate,
    env: &mut CompareEnv<'_>,
) -> Result<ComparePredicate, ComparePlanError> {
    let mut state = LowerPredState {
        work: Vec::with_capacity(8_usize),
        results: Vec::with_capacity(8_usize),
    };
    state.work.push(LowerPredWork::VisitOpt(pred));
    while let Some(step) = state.work.pop() {
        match step {
            LowerPredWork::VisitOpt(mut opt) => match &mut opt {
                WrittenOptionalPredicate::Unconditional => {
                    state.results.push(ComparePredicate::True);
                }
                WrittenOptionalPredicate::Predicate(inner) => {
                    let taken = mem::replace(&mut **inner, empty_pred());
                    state.work.push(LowerPredWork::Visit(taken));
                }
            },
            LowerPredWork::Visit(cur) => state.visit_node(cur, env)?,
            LowerPredWork::BuildAnd => {
                if let (Some(rhs), Some(lhs)) = (state.results.pop(), state.results.pop()) {
                    state
                        .results
                        .push(ComparePredicate::And(Box::new(lhs), Box::new(rhs)));
                }
            }
            LowerPredWork::BuildOr => {
                if let (Some(rhs), Some(lhs)) = (state.results.pop(), state.results.pop()) {
                    state
                        .results
                        .push(ComparePredicate::Or(Box::new(lhs), Box::new(rhs)));
                }
            }
            LowerPredWork::BuildNotExists(relation) => {
                drop(env.bindings.pop());
                if let Some(lowered) = state.results.pop() {
                    state.results.push(ComparePredicate::NotExists {
                        relation,
                        predicate: Box::new(lowered),
                    });
                }
            }
            LowerPredWork::BuildExists(relation) => {
                drop(env.bindings.pop());
                if let Some(lowered) = state.results.pop() {
                    state.results.push(ComparePredicate::Exists {
                        relation,
                        predicate: Box::new(lowered),
                    });
                }
            }
            LowerPredWork::BuildCount(prepared) => {
                drop(env.bindings.pop());
                if let Some(lowered) = state.results.pop() {
                    state.results.push(ComparePredicate::Count {
                        relation: prepared.relation,
                        distinct: prepared.distinct,
                        predicate: Box::new(lowered),
                        comparison: prepared.comparison,
                        rhs: prepared.rhs,
                    });
                }
            }
        }
    }
    state
        .results
        .pop()
        .ok_or(ComparePlanError::InvalidExpression)
}
