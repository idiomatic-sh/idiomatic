//! Iterative lowering of written window `Series` expressions for `where` aggregates.

use super::ConditionEnv;
use super::scalar::{BoundScalar, check_stream_eligible};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::schema::ScalarDomain;
use crate::pattern_plan::types::{MatchProperty, MatchValue, PatternFault, Series};
use ryo_ryoql::pattern::types::WrittenValue;

/// Scalar domain produced by a window `Series`.
struct SeriesDomain(ScalarDomain);

impl From<&Series> for SeriesDomain {
    fn from(series: &Series) -> Self {
        Self(match series {
            Series::Value(expr) => ScalarDomain::from(expr.as_ref()),
            Series::Start(_)
            | Series::Column(_, _)
            | Series::Difference(_, _)
            | Series::PriorMax(_, _) => ScalarDomain::Number,
        })
    }
}

/// Worklist instruction for iterative `BoundSeries` lowering.
enum SeriesTask<'a> {
    /// Lower one series expression node.
    Eval(&'a WrittenValue),
    /// Pop two numeric series and construct `Series::Difference`.
    FinishDifference,
    /// Pop two numeric series and construct `Series::PriorMax`.
    FinishPriorMax,
}

/// Window series (numeric or text) bound to dense capture slots.
pub(super) struct BoundSeries(pub(super) Series);

impl TryFrom<(&WrittenValue, &mut ConditionEnv<'_>)> for BoundSeries {
    type Error = PatternFault;

    fn try_from((value, env): (&WrittenValue, &mut ConditionEnv<'_>)) -> Result<Self, Self::Error> {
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
                        let (column, presence) = BoundScalar::lower_with_window(node, &mut *env)?;
                        if let MatchValue::Read(slot, MatchProperty::Start) = column {
                            results.push(Series::Start(slot));
                        } else if ScalarDomain::from(&column) == ScalarDomain::Number
                            && let MatchValue::Read(slot, MatchProperty::Fact(field)) = column
                        {
                            results.push(Series::Column(slot, field));
                        } else {
                            check_stream_eligible(&column, presence)?;
                            results.push(Series::Value(Box::new(column)));
                        }
                    } else {
                        let (scalar, presence) = BoundScalar::lower_with_window(node, &mut *env)?;
                        check_stream_eligible(&scalar, presence)?;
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
                    if SeriesDomain::from(&left).0 != ScalarDomain::Number
                        || SeriesDomain::from(&right).0 != ScalarDomain::Number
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
        results.pop().map(Self).ok_or(PatternFault::Element)
    }
}
