//! Iterative parameter substitution for `WrittenValue`, `WrittenComparison`, and `WrittenOrBranches`.

use super::super::errors::ComparePlanError;
use super::leaf::{BoundParams, finish_call_value};
use ryo_ryoql::pattern::types::{
    WrittenCompareBinding, WrittenComparePredicate, WrittenComparison, WrittenDistinctSpec,
    WrittenOptionalPredicate, WrittenOrBranches, WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;

/// Worklist step for iterative post-order `WrittenValue` substitution.
enum SubValueWork<'a> {
    /// Descend into a `WrittenValue` node.
    Visit(&'a WrittenValue),
    /// Combine the last `usize` substituted items into a `Tuple`.
    BuildTuple(usize),
    /// Combine the last `usize` substituted arguments into a `Call`.
    BuildCall(&'a WordText, usize),
    /// Combine the top two substituted operands into an `Add`.
    BuildAdd,
    /// Combine the top two substituted operands into a `Subtract`.
    BuildSubtract,
}

/// Substitute parameters inside one `WrittenValue` iteratively.
pub(super) fn sub_value(
    value: &WrittenValue,
    env: &BoundParams<'_>,
) -> Result<WrittenValue, ComparePlanError> {
    let mut work = Vec::with_capacity(8_usize);
    work.push(SubValueWork::Visit(value));
    let mut results = Vec::with_capacity(8_usize);
    while let Some(step) = work.pop() {
        match step {
            SubValueWork::Visit(cur) => match cur {
                WrittenValue::Tuple(items) => {
                    work.push(SubValueWork::BuildTuple(items.len()));
                    work.extend(items.iter().rev().map(SubValueWork::Visit));
                }
                WrittenValue::Call(func, args) => {
                    work.push(SubValueWork::BuildCall(func, args.len()));
                    work.extend(args.iter().rev().map(SubValueWork::Visit));
                }
                WrittenValue::Add(lhs, rhs) => {
                    work.push(SubValueWork::BuildAdd);
                    work.push(SubValueWork::Visit(rhs));
                    work.push(SubValueWork::Visit(lhs));
                }
                WrittenValue::Subtract(lhs, rhs) => {
                    work.push(SubValueWork::BuildSubtract);
                    work.push(SubValueWork::Visit(rhs));
                    work.push(SubValueWork::Visit(lhs));
                }
                WrittenValue::Param(_)
                | WrittenValue::ByteSet(_)
                | WrittenValue::NumberSet(_)
                | WrittenValue::Path(_)
                | WrittenValue::Bytes(_)
                | WrittenValue::TupleSet(_)
                | WrittenValue::Number(_)
                | WrittenValue::Property(..) => results.push(env.sub_value_leaf(cur)?),
            },
            SubValueWork::BuildTuple(count) => {
                let start = results.len().saturating_sub(count);
                let items = results.drain(start..).collect();
                results.push(WrittenValue::Tuple(items));
            }
            SubValueWork::BuildCall(func, count) => {
                finish_call_value(func, &mut results, count);
            }
            SubValueWork::BuildAdd => {
                if let (Some(rhs), Some(lhs)) = (results.pop(), results.pop()) {
                    results.push(WrittenValue::Add(Box::new(lhs), Box::new(rhs)));
                }
            }
            SubValueWork::BuildSubtract => {
                if let (Some(rhs), Some(lhs)) = (results.pop(), results.pop()) {
                    results.push(WrittenValue::Subtract(Box::new(lhs), Box::new(rhs)));
                }
            }
        }
    }
    results.pop().ok_or(ComparePlanError::InvalidExpression)
}

/// Substitute parameters inside one `WrittenComparison`.
pub(super) fn sub_comparison(
    comp: &WrittenComparison,
    env: &BoundParams<'_>,
) -> Result<WrittenComparison, ComparePlanError> {
    Ok(WrittenComparison {
        left: sub_value(&comp.left, env)?,
        operator: comp.operator.clone(),
        right: sub_value(&comp.right, env)?,
    })
}

/// Substitute parameters inside a `WrittenComparePredicate::Cyclic` leaf.
pub(super) fn sub_cyclic_pred(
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
pub(super) fn finish_sub_not_exists(
    binding: &WrittenCompareBinding,
    predicate: WrittenOptionalPredicate,
) -> WrittenComparePredicate {
    WrittenComparePredicate::NotExists {
        binding: binding.clone(),
        predicate,
    }
}

/// Construct a substituted `Exists` predicate from its binding and inner optional predicate.
pub(super) fn finish_sub_exists(
    binding: &WrittenCompareBinding,
    predicate: WrittenOptionalPredicate,
) -> WrittenComparePredicate {
    WrittenComparePredicate::Exists {
        binding: binding.clone(),
        predicate,
    }
}

/// Construct a substituted `Count` predicate after substituting its inner optional predicate.
pub(super) fn finish_sub_count_pred(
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

/// Substitute parameters inside `WrittenOrBranches`.
pub(super) fn sub_or_groups(
    groups: &[WrittenOrBranches],
    env: &BoundParams<'_>,
) -> Result<Vec<WrittenOrBranches>, ComparePlanError> {
    groups
        .iter()
        .map(|group| {
            let branches = group
                .0
                .iter()
                .map(|branch| {
                    branch
                        .iter()
                        .map(|comp| {
                            Ok(WrittenComparison {
                                left: sub_value(&comp.left, env)?,
                                operator: comp.operator.clone(),
                                right: sub_value(&comp.right, env)?,
                            })
                        })
                        .collect::<Result<Vec<_>, ComparePlanError>>()
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(WrittenOrBranches(branches))
        })
        .collect()
}
