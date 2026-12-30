//! Iterative parameter substitution for owned Stage-2 `WrittenOptionalPredicate` trees.

use super::super::super::super::errors::ComparePlanError;
use super::super::constants::EMPTY_TEXT;
use super::super::types::{BoundParams, SubCountHeader, SubPredState, SubPredWork};
use super::substitute_val;
use ryo_relations::cells::types::Integer;
use ryo_ryoql::pattern::types::{
    WrittenCompareBinding, WrittenComparePredicate, WrittenComparison, WrittenDistinctSpec,
    WrittenOptionalPredicate, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::mem;

/// Construct a zero-allocation sentinel `WrittenComparePredicate` for moving out of `Drop` boxes.
fn empty_written_pred() -> WrittenComparePredicate {
    WrittenComparePredicate::Compare(WrittenComparison {
        left: WrittenValue::Number(Integer::from(0_i64)),
        operator: WordText::from(EMPTY_TEXT),
        right: WrittenValue::Number(Integer::from(0_i64)),
    })
}

/// Construct a zero-allocation sentinel `WrittenCompareBinding` for moving out of `Drop` nodes.
fn empty_written_binding() -> WrittenCompareBinding {
    WrittenCompareBinding {
        alias: WordText::from(EMPTY_TEXT),
        relation: WordText::from(EMPTY_TEXT),
    }
}

impl SubPredState {
    /// Expand one owned `WrittenComparePredicate` onto `self.work` or `self.preds`.
    fn visit_pred(
        &mut self,
        mut cur: WrittenComparePredicate,
        env: &BoundParams<'_>,
    ) -> Result<(), ComparePlanError> {
        match &mut cur {
            WrittenComparePredicate::And(lhs, rhs) => {
                let taken_lhs = mem::replace(&mut **lhs, empty_written_pred());
                let taken_rhs = mem::replace(&mut **rhs, empty_written_pred());
                self.work.push(SubPredWork::BuildAnd);
                self.work.push(SubPredWork::Visit(taken_rhs));
                self.work.push(SubPredWork::Visit(taken_lhs));
            }
            WrittenComparePredicate::Or(lhs, rhs) => {
                let taken_lhs = mem::replace(&mut **lhs, empty_written_pred());
                let taken_rhs = mem::replace(&mut **rhs, empty_written_pred());
                self.work.push(SubPredWork::BuildOr);
                self.work.push(SubPredWork::Visit(taken_rhs));
                self.work.push(SubPredWork::Visit(taken_lhs));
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
                self.preds.push(WrittenComparePredicate::Compare(
                    substitute_val::substitute_comparison(taken, env)?,
                ));
            }
            WrittenComparePredicate::NotExists { binding, predicate } => {
                let taken_binding = mem::replace(binding, empty_written_binding());
                let taken_pred = mem::replace(predicate, WrittenOptionalPredicate::Unconditional);
                self.work.push(SubPredWork::BuildNotExists(taken_binding));
                self.work.push(SubPredWork::VisitOpt(taken_pred));
            }
            WrittenComparePredicate::Exists { binding, predicate } => {
                let taken_binding = mem::replace(binding, empty_written_binding());
                let taken_pred = mem::replace(predicate, WrittenOptionalPredicate::Unconditional);
                self.work.push(SubPredWork::BuildExists(taken_binding));
                self.work.push(SubPredWork::VisitOpt(taken_pred));
            }
            WrittenComparePredicate::Count {
                binding,
                distinct,
                predicate,
                operator,
                rhs,
            } => {
                let taken_binding = mem::replace(binding, empty_written_binding());
                let taken_distinct = mem::replace(distinct, WrittenDistinctSpec::AllRows);
                let taken_pred = mem::replace(predicate, WrittenOptionalPredicate::Unconditional);
                let taken_op = mem::replace(operator, WordText::from(EMPTY_TEXT));
                let taken_rhs = mem::replace(rhs, WrittenValue::Number(Integer::from(0_i64)));
                self.work
                    .push(SubPredWork::BuildCount(Box::new(SubCountHeader {
                        binding: taken_binding,
                        distinct: taken_distinct,
                        operator: taken_op,
                        rhs: taken_rhs,
                    })));
                self.work.push(SubPredWork::VisitOpt(taken_pred));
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
                self.preds.push(WrittenComparePredicate::Cyclic {
                    edge_relation: taken_rel,
                    src_column: taken_src,
                    dst_column: taken_dst,
                    from_expr: substitute_val::substitute_value(taken_from, env)?,
                    to_expr: substitute_val::substitute_value(taken_to, env)?,
                });
            }
        }
        Ok(())
    }
}

/// Iteratively substitute `$param` references throughout an owned `WrittenOptionalPredicate`.
pub(super) fn substitute_opt_pred(
    pred: WrittenOptionalPredicate,
    env: &BoundParams<'_>,
) -> Result<WrittenOptionalPredicate, ComparePlanError> {
    let mut state = SubPredState {
        work: Vec::with_capacity(8_usize),
        preds: Vec::with_capacity(8_usize),
        opt_preds: Vec::with_capacity(4_usize),
    };
    state.work.push(SubPredWork::VisitOpt(pred));
    while let Some(step) = state.work.pop() {
        match step {
            SubPredWork::VisitOpt(mut opt) => match &mut opt {
                WrittenOptionalPredicate::Unconditional => {
                    state
                        .opt_preds
                        .push(WrittenOptionalPredicate::Unconditional);
                }
                WrittenOptionalPredicate::Predicate(inner) => {
                    let taken = mem::replace(&mut **inner, empty_written_pred());
                    state.work.push(SubPredWork::BuildOptPredicate);
                    state.work.push(SubPredWork::Visit(taken));
                }
            },
            SubPredWork::BuildOptPredicate => {
                if let Some(inner) = state.preds.pop() {
                    state
                        .opt_preds
                        .push(WrittenOptionalPredicate::Predicate(Box::new(inner)));
                }
            }
            SubPredWork::Visit(cur) => state.visit_pred(cur, env)?,
            SubPredWork::BuildAnd => {
                if let (Some(rhs), Some(lhs)) = (state.preds.pop(), state.preds.pop()) {
                    state
                        .preds
                        .push(WrittenComparePredicate::And(Box::new(lhs), Box::new(rhs)));
                }
            }
            SubPredWork::BuildOr => {
                if let (Some(rhs), Some(lhs)) = (state.preds.pop(), state.preds.pop()) {
                    state
                        .preds
                        .push(WrittenComparePredicate::Or(Box::new(lhs), Box::new(rhs)));
                }
            }
            SubPredWork::BuildNotExists(binding) => {
                if let Some(predicate) = state.opt_preds.pop() {
                    state
                        .preds
                        .push(WrittenComparePredicate::NotExists { binding, predicate });
                }
            }
            SubPredWork::BuildExists(binding) => {
                if let Some(predicate) = state.opt_preds.pop() {
                    state
                        .preds
                        .push(WrittenComparePredicate::Exists { binding, predicate });
                }
            }
            SubPredWork::BuildCount(header) => {
                if let Some(predicate) = state.opt_preds.pop() {
                    state.preds.push(WrittenComparePredicate::Count {
                        binding: header.binding,
                        distinct: header.distinct,
                        predicate,
                        operator: header.operator,
                        rhs: substitute_val::substitute_value(header.rhs, env)?,
                    });
                }
            }
        }
    }
    state
        .opt_preds
        .pop()
        .ok_or(ComparePlanError::InvalidExpression)
}
