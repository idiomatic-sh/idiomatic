//! Iterative lowering of written window `Series` expressions for `where` aggregates.

use super::super::types::{BoundScalarWithWindow, SeriesTask};
use super::conditions_leaf;
use super::conditions_scalar;
use super::scalar_domain;
use crate::pattern_lower::types::{ConditionEnv, ScalarDomain};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{MatchProperty, MatchValue, PatternFault, Series};
use ryo_ryoql::pattern::types::WrittenValue;

/// Determine the scalar domain produced by a lowered window `Series`.
fn series_domain(series: &Series) -> ScalarDomain {
    match series {
        Series::Value(expr) => scalar_domain::classify_domain(expr.as_ref()),
        Series::Start(_)
        | Series::Column(_, _)
        | Series::Difference(_, _)
        | Series::PriorMax(_, _) => ScalarDomain::Number,
    }
}

/// Iteratively lower a written window `Series` expression bound to dense capture slots.
pub(super) fn lower_series(
    value: &WrittenValue,
    env: &mut ConditionEnv<'_>,
) -> Result<Series, PatternFault> {
    let mut tasks = Vec::with_capacity(8_usize);
    tasks.push(SeriesTask::Eval(value));
    let mut results = Vec::with_capacity(8_usize);
    while let Some(task) = tasks.pop() {
        match task {
            SeriesTask::Eval(node) => {
                if let WrittenValue::Subtract(lhs, rhs) = node {
                    tasks.push(SeriesTask::FinishDifference);
                    tasks.push(SeriesTask::Eval(rhs));
                    tasks.push(SeriesTask::Eval(lhs));
                } else if let WrittenValue::Call(name, args) = node
                    && name.as_ref() == words::PRIOR_MAX
                    && let [values, keys] = args.as_slice()
                {
                    tasks.push(SeriesTask::FinishPriorMax);
                    tasks.push(SeriesTask::Eval(keys));
                    tasks.push(SeriesTask::Eval(values));
                } else if let WrittenValue::Property(..) = node {
                    let BoundScalarWithWindow {
                        value: column,
                        presence,
                    } = conditions_scalar::lower_scalar_with_window(node, env)?;
                    if let MatchValue::Read(slot, MatchProperty::Start) = column {
                        results.push(Series::Start(slot));
                    } else if scalar_domain::classify_domain(&column) == ScalarDomain::Number
                        && let MatchValue::Read(slot, MatchProperty::Fact(field)) = column
                    {
                        results.push(Series::Column(slot, field));
                    } else {
                        conditions_leaf::check_stream_eligible(&column, presence)?;
                        results.push(Series::Value(Box::new(column)));
                    }
                } else {
                    let BoundScalarWithWindow {
                        value: scalar,
                        presence,
                    } = conditions_scalar::lower_scalar_with_window(node, env)?;
                    conditions_leaf::check_stream_eligible(&scalar, presence)?;
                    results.push(Series::Value(Box::new(scalar)));
                }
            }
            SeriesTask::FinishDifference | SeriesTask::FinishPriorMax => {
                let Some(right) = results.pop() else {
                    return Err(PatternFault::Element);
                };
                let Some(left) = results.pop() else {
                    return Err(PatternFault::Element);
                };
                if series_domain(&left) != ScalarDomain::Number
                    || series_domain(&right) != ScalarDomain::Number
                {
                    return Err(PatternFault::Element);
                }
                results.push(if matches!(task, SeriesTask::FinishDifference) {
                    Series::Difference(Box::new(left), Box::new(right))
                } else {
                    Series::PriorMax(Box::new(left), Box::new(right))
                });
            }
        }
    }
    results.pop().ok_or(PatternFault::Element)
}
