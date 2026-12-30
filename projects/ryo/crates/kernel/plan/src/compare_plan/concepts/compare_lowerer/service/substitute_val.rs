//! Iterative parameter substitution for owned `WrittenValue`, `WrittenComparison`, `WrapperStep`, and `WrittenOrBranches`.

use super::super::super::super::errors::ComparePlanError;
use super::super::constants::EMPTY_TEXT;
use super::super::types::{BoundParams, SubValueWork};
use super::substitute_leaf;
use ryo_relations::cells::types::Integer;
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{WrapperStep, WrittenComparison, WrittenOrBranches, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;
use std::mem;

/// Iteratively substitute `$param` references throughout an owned `WrittenValue`.
pub(super) fn substitute_value(
    value: WrittenValue,
    env: &BoundParams<'_>,
) -> Result<WrittenValue, ComparePlanError> {
    let mut work = Vec::with_capacity(8_usize);
    work.push(SubValueWork::Visit(value));
    let mut results = Vec::with_capacity(8_usize);
    while let Some(step) = work.pop() {
        match step {
            SubValueWork::Visit(mut cur) => match &mut cur {
                WrittenValue::Tuple(items) => {
                    let taken = mem::take(items);
                    work.push(SubValueWork::BuildTuple(Count(taken.len())));
                    work.extend(taken.into_iter().rev().map(SubValueWork::Visit));
                }
                WrittenValue::Call(func, args) => {
                    let taken_func = mem::replace(func, WordText::from(EMPTY_TEXT));
                    let taken_args = mem::take(args);
                    work.push(SubValueWork::BuildCall(taken_func, Count(taken_args.len())));
                    work.extend(taken_args.into_iter().rev().map(SubValueWork::Visit));
                }
                WrittenValue::Add(lhs, rhs) => {
                    let taken_lhs =
                        mem::replace(&mut **lhs, WrittenValue::Number(Integer::from(0_i64)));
                    let taken_rhs =
                        mem::replace(&mut **rhs, WrittenValue::Number(Integer::from(0_i64)));
                    work.push(SubValueWork::BuildAdd);
                    work.push(SubValueWork::Visit(taken_rhs));
                    work.push(SubValueWork::Visit(taken_lhs));
                }
                WrittenValue::Subtract(lhs, rhs) => {
                    let taken_lhs =
                        mem::replace(&mut **lhs, WrittenValue::Number(Integer::from(0_i64)));
                    let taken_rhs =
                        mem::replace(&mut **rhs, WrittenValue::Number(Integer::from(0_i64)));
                    work.push(SubValueWork::BuildSubtract);
                    work.push(SubValueWork::Visit(taken_rhs));
                    work.push(SubValueWork::Visit(taken_lhs));
                }
                WrittenValue::Param(_)
                | WrittenValue::ByteSet(_)
                | WrittenValue::NumberSet(_)
                | WrittenValue::Path(_)
                | WrittenValue::Bytes(_)
                | WrittenValue::TupleSet(_)
                | WrittenValue::Number(_)
                | WrittenValue::Property(..) => {
                    results.push(substitute_leaf::substitute_value_leaf(cur, env)?);
                }
            },
            SubValueWork::BuildTuple(count) => {
                let start = results.len().saturating_sub(count.0);
                let items = results.drain(start..).collect();
                results.push(WrittenValue::Tuple(items));
            }
            SubValueWork::BuildCall(func, count) => {
                let start = results.len().saturating_sub(count.0);
                let args = results.drain(start..).collect();
                results.push(WrittenValue::Call(func, args));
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

/// Substitute `$param` references inside an owned `WrittenComparison`.
pub(super) fn substitute_comparison(
    comp: WrittenComparison,
    env: &BoundParams<'_>,
) -> Result<WrittenComparison, ComparePlanError> {
    Ok(WrittenComparison {
        left: substitute_value(comp.left, env)?,
        operator: comp.operator,
        right: substitute_value(comp.right, env)?,
    })
}

/// Substitute `$param` references inside owned `WrittenOrBranches`.
pub(super) fn substitute_or_groups(
    groups: Vec<WrittenOrBranches>,
    env: &BoundParams<'_>,
) -> Result<Vec<WrittenOrBranches>, ComparePlanError> {
    groups
        .into_iter()
        .map(|group| {
            let branches = group
                .0
                .into_iter()
                .map(|branch| {
                    branch
                        .into_iter()
                        .map(|comp| substitute_comparison(comp, env))
                        .collect::<Result<Vec<_>, ComparePlanError>>()
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(WrittenOrBranches(branches))
        })
        .collect()
}

/// Substitute `$param` references inside an owned `WrapperStep`.
pub(super) fn substitute_wrapper_step(
    step: WrapperStep,
    env: &BoundParams<'_>,
) -> Result<WrapperStep, ComparePlanError> {
    Ok(WrapperStep {
        kind: step.kind,
        field: step.field,
        properties: step
            .properties
            .into_iter()
            .map(|prop| substitute_leaf::substitute_node_property(prop, env))
            .collect::<Result<Vec<_>, ComparePlanError>>()?,
    })
}
