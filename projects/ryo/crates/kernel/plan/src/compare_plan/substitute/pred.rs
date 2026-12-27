//! Iterative parameter substitution for Stage-2 `WrittenOptionalPredicate` trees.

use super::super::errors::ComparePlanError;
use super::{BoundParams, sub_comparison, sub_value};
use ryo_ryoql::pattern::types::{
    WrittenCompareBinding, WrittenComparePredicate, WrittenDistinctSpec, WrittenOptionalPredicate,
    WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;

/// Substitute parameters inside a `WrittenComparePredicate::Cyclic` leaf.
fn sub_cyclic_pred(
    edge_relation: &WordText,
    src_column: &WordText,
    dst_column: &WordText,
    from_expr: &WrittenValue,
    to_expr: &WrittenValue,
    env: &BoundParams<'_>,
) -> Result<WrittenComparePredicate, ComparePlanError> {
    Ok(WrittenComparePredicate::Cyclic {
        edge_relation: edge_relation.clone(),
        src_column: src_column.clone(),
        dst_column: dst_column.clone(),
        from_expr: sub_value(from_expr, env)?,
        to_expr: sub_value(to_expr, env)?,
    })
}

/// Construct a substituted `NotExists` predicate from its binding and inner optional predicate.
fn finish_not_exists(
    binding: &WrittenCompareBinding,
    predicate: WrittenOptionalPredicate,
) -> WrittenComparePredicate {
    WrittenComparePredicate::NotExists {
        binding: binding.clone(),
        predicate,
    }
}

/// Construct a substituted `Exists` predicate from its binding and inner optional predicate.
fn finish_exists(
    binding: &WrittenCompareBinding,
    predicate: WrittenOptionalPredicate,
) -> WrittenComparePredicate {
    WrittenComparePredicate::Exists {
        binding: binding.clone(),
        predicate,
    }
}

/// Construct a substituted `Count` predicate after substituting its inner optional predicate.
fn finish_count_pred(
    binding: &WrittenCompareBinding,
    distinct: &WrittenDistinctSpec,
    predicate: WrittenOptionalPredicate,
    operator: &WordText,
    rhs: &WrittenValue,
    env: &BoundParams<'_>,
) -> Result<WrittenComparePredicate, ComparePlanError> {
    Ok(WrittenComparePredicate::Count {
        binding: binding.clone(),
        distinct: distinct.clone(),
        predicate,
        operator: operator.clone(),
        rhs: sub_value(rhs, env)?,
    })
}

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

/// Enqueue or substitute one `WrittenComparePredicate` node during iterative traversal.
fn visit_sub_predicate<'a>(
    cur: &'a WrittenComparePredicate,
    env: &BoundParams<'_>,
    work: &mut Vec<SubPredWork<'a>>,
    preds: &mut Vec<WrittenComparePredicate>,
) -> Result<(), ComparePlanError> {
    match cur {
        WrittenComparePredicate::And(lhs, rhs) => {
            work.push(SubPredWork::BuildAnd);
            work.push(SubPredWork::Visit(rhs));
            work.push(SubPredWork::Visit(lhs));
        }
        WrittenComparePredicate::Or(lhs, rhs) => {
            work.push(SubPredWork::BuildOr);
            work.push(SubPredWork::Visit(rhs));
            work.push(SubPredWork::Visit(lhs));
        }
        WrittenComparePredicate::Compare(comp) => {
            preds.push(WrittenComparePredicate::Compare(sub_comparison(comp, env)?));
        }
        WrittenComparePredicate::NotExists { binding, predicate } => {
            work.push(SubPredWork::BuildNotExists(binding));
            work.push(SubPredWork::VisitOpt(predicate));
        }
        WrittenComparePredicate::Exists { binding, predicate } => {
            work.push(SubPredWork::BuildExists(binding));
            work.push(SubPredWork::VisitOpt(predicate));
        }
        WrittenComparePredicate::Count {
            binding,
            distinct,
            predicate,
            operator,
            rhs,
        } => {
            work.push(SubPredWork::BuildCount {
                binding,
                distinct,
                operator,
                rhs,
            });
            work.push(SubPredWork::VisitOpt(predicate));
        }
        WrittenComparePredicate::Cyclic {
            edge_relation,
            src_column,
            dst_column,
            from_expr,
            to_expr,
        } => preds.push(sub_cyclic_pred(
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

/// Substitute parameters iteratively inside an optional Stage-2 predicate tree.
pub(super) fn sub_opt_pred(
    pred: &WrittenOptionalPredicate,
    env: &BoundParams<'_>,
) -> Result<WrittenOptionalPredicate, ComparePlanError> {
    let mut work = vec![SubPredWork::VisitOpt(pred)];
    let mut preds = Vec::new();
    let mut opt_preds = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            SubPredWork::VisitOpt(WrittenOptionalPredicate::Unconditional) => {
                opt_preds.push(WrittenOptionalPredicate::Unconditional);
            }
            SubPredWork::VisitOpt(WrittenOptionalPredicate::Predicate(inner)) => {
                work.push(SubPredWork::BuildOptPredicate);
                work.push(SubPredWork::Visit(inner));
            }
            SubPredWork::BuildOptPredicate => {
                if let Some(inner) = preds.pop() {
                    opt_preds.push(WrittenOptionalPredicate::Predicate(Box::new(inner)));
                }
            }
            SubPredWork::Visit(cur) => visit_sub_predicate(cur, env, &mut work, &mut preds)?,
            SubPredWork::BuildAnd => {
                if let (Some(rhs), Some(lhs)) = (preds.pop(), preds.pop()) {
                    preds.push(WrittenComparePredicate::And(Box::new(lhs), Box::new(rhs)));
                }
            }
            SubPredWork::BuildOr => {
                if let (Some(rhs), Some(lhs)) = (preds.pop(), preds.pop()) {
                    preds.push(WrittenComparePredicate::Or(Box::new(lhs), Box::new(rhs)));
                }
            }
            SubPredWork::BuildNotExists(binding) => {
                if let Some(predicate) = opt_preds.pop() {
                    preds.push(finish_not_exists(binding, predicate));
                }
            }
            SubPredWork::BuildExists(binding) => {
                if let Some(predicate) = opt_preds.pop() {
                    preds.push(finish_exists(binding, predicate));
                }
            }
            SubPredWork::BuildCount {
                binding,
                distinct,
                operator,
                rhs,
            } => {
                if let Some(predicate) = opt_preds.pop() {
                    preds.push(finish_count_pred(
                        binding, distinct, predicate, operator, rhs, env,
                    )?);
                }
            }
        }
    }
    opt_preds.pop().ok_or(ComparePlanError::InvalidExpression)
}
