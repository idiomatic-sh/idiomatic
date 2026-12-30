//! Iterative lowering of written scalar expressions with O(1) bottom-up window presence tracking.

use super::super::types::{
    BinaryArith, BoundScalarWithWindow, LeafScalarOutcome, ScalarTask, StreamCallKind, TextArgKind,
    TextUnaryKind, WindowPresence,
};
use super::conditions_leaf;
use super::scalar_domain;
use crate::pattern_lower::types::{ConditionEnv, LoweredScalar, ScalarDomain};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{MatchValue, PatternFault};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::WrittenValue;

/// Combine the window presence flags of two child scalar expressions.
fn merge_presence(left: WindowPresence, right: WindowPresence) -> WindowPresence {
    match (left, right) {
        (WindowPresence::Absent, WindowPresence::Absent) => WindowPresence::Absent,
        (WindowPresence::Present, _) | (_, WindowPresence::Present) => WindowPresence::Present,
    }
}

/// Schedule one compound `WrittenValue` onto the scalar worklist.
pub(super) fn schedule_compound<'a>(
    value: &'a WrittenValue,
    tasks: &mut Vec<ScalarTask<'a>>,
) -> Result<(), PatternFault> {
    match value {
        WrittenValue::Tuple(items) => {
            if items.len() < 2 {
                return Err(PatternFault::Element);
            }
            tasks.push(ScalarTask::FinishTuple(Count(items.len())));
            tasks.extend(
                items
                    .iter()
                    .rev()
                    .flat_map(|item| [ScalarTask::CheckTupleItem, ScalarTask::Eval(item)]),
            );
        }
        WrittenValue::Add(lhs, rhs) => {
            tasks.push(ScalarTask::FinishBinary(BinaryArith::Add));
            tasks.push(ScalarTask::Eval(rhs));
            tasks.push(ScalarTask::Eval(lhs));
        }
        WrittenValue::Subtract(lhs, rhs) => {
            tasks.push(ScalarTask::FinishBinary(BinaryArith::Subtract));
            tasks.push(ScalarTask::Eval(rhs));
            tasks.push(ScalarTask::Eval(lhs));
        }
        WrittenValue::Call(function, args) => match (function.as_ref(), args.as_slice()) {
            (
                words::FIRST_IN_FILE
                | words::PREV_IN_FILE
                | words::PRIOR_COUNT_IN_FILE
                | words::COUNT_IN_FILE,
                [source],
            ) => {
                let kind = match function.as_ref() {
                    words::FIRST_IN_FILE => StreamCallKind::First,
                    words::PREV_IN_FILE => StreamCallKind::Prev,
                    words::PRIOR_COUNT_IN_FILE => StreamCallKind::PriorCount,
                    _ => StreamCallKind::Count,
                };
                tasks.push(ScalarTask::FinishStream(kind));
                tasks.push(ScalarTask::Eval(source));
            }
            (words::CONCAT, [_, rest @ ..]) if !rest.is_empty() => {
                tasks.push(ScalarTask::FinishConcat(Count(args.len())));
                tasks.extend(
                    args.iter()
                        .rev()
                        .flat_map(|arg| [ScalarTask::CheckTextArg, ScalarTask::Eval(arg)]),
                );
            }
            (words::STRIP_PREFIX | words::STRIP_SUFFIX, [source, WrittenValue::Bytes(prefix)]) => {
                let kind = if function.as_ref() == words::STRIP_PREFIX {
                    TextArgKind::StripPrefix
                } else {
                    TextArgKind::StripSuffix
                };
                tasks.push(ScalarTask::FinishTextWithArg(kind, prefix));
                tasks.push(ScalarTask::Eval(source));
            }
            (words::LEN | words::LOWER | words::NATURAL_KEY, [source]) => {
                let kind = match function.as_ref() {
                    words::LEN => TextUnaryKind::CharLen,
                    words::LOWER => TextUnaryKind::Lower,
                    _ => TextUnaryKind::NaturalKey,
                };
                tasks.push(ScalarTask::FinishTextUnary(kind));
                tasks.push(ScalarTask::Eval(source));
            }
            (
                words::COUNT_MATCHES | words::DISTINCT_MATCHES,
                [source, WrittenValue::Bytes(pattern)],
            ) => {
                let kind = if function.as_ref() == words::COUNT_MATCHES {
                    TextArgKind::CountMatches
                } else {
                    TextArgKind::DistinctMatches
                };
                tasks.push(ScalarTask::FinishTextWithArg(kind, pattern));
                tasks.push(ScalarTask::Eval(source));
            }
            _ => return Err(PatternFault::Element),
        },
        WrittenValue::Path(_)
        | WrittenValue::NumberSet(_)
        | WrittenValue::Param(_)
        | WrittenValue::Bytes(_)
        | WrittenValue::ByteSet(_)
        | WrittenValue::TupleSet(_)
        | WrittenValue::Number(_)
        | WrittenValue::Property(..) => return Err(PatternFault::Element),
    }
    Ok(())
}

/// Complete one binary arithmetic operation on the top two value-stack entries.
pub(super) fn finish_binary(
    op: BinaryArith,
    values: &mut Vec<BoundScalarWithWindow>,
) -> Result<(), PatternFault> {
    let Some(right) = values.pop() else {
        return Err(PatternFault::Element);
    };
    let Some(left) = values.pop() else {
        return Err(PatternFault::Element);
    };
    if scalar_domain::classify_domain(&left.value) != ScalarDomain::Number
        || scalar_domain::classify_domain(&right.value) != ScalarDomain::Number
    {
        return Err(PatternFault::Element);
    }
    let combined = match op {
        BinaryArith::Add => MatchValue::Add(Box::new(left.value), Box::new(right.value)),
        BinaryArith::Subtract => MatchValue::Subtract(Box::new(left.value), Box::new(right.value)),
    };
    values.push(BoundScalarWithWindow {
        value: combined,
        presence: merge_presence(left.presence, right.presence),
    });
    Ok(())
}

/// Complete one unary text operation on the top value-stack entry.
pub(super) fn finish_text_unary(
    kind: TextUnaryKind,
    values: &mut Vec<BoundScalarWithWindow>,
) -> Result<(), PatternFault> {
    let Some(input) = values.pop() else {
        return Err(PatternFault::Element);
    };
    if scalar_domain::classify_domain(&input.value) != ScalarDomain::Text {
        return Err(PatternFault::Element);
    }
    let wrapped = match kind {
        TextUnaryKind::CharLen => MatchValue::CharLen(Box::new(input.value)),
        TextUnaryKind::Lower => MatchValue::Lower(Box::new(input.value)),
        TextUnaryKind::NaturalKey => MatchValue::NaturalKey(Box::new(input.value)),
    };
    values.push(BoundScalarWithWindow {
        value: wrapped,
        presence: input.presence,
    });
    Ok(())
}

/// Complete one file-stream aggregate operation on the top value-stack entry.
pub(super) fn finish_stream(
    kind: StreamCallKind,
    values: &mut Vec<BoundScalarWithWindow>,
) -> Result<(), PatternFault> {
    let Some(input) = values.pop() else {
        return Err(PatternFault::Element);
    };
    conditions_leaf::check_stream_eligible(&input.value, input.presence)?;
    let wrapped = match kind {
        StreamCallKind::First => MatchValue::FirstInFile(Box::new(input.value)),
        StreamCallKind::Prev => MatchValue::PrevInFile(Box::new(input.value)),
        StreamCallKind::PriorCount => MatchValue::PriorCountInFile(Box::new(input.value)),
        StreamCallKind::Count => MatchValue::CountInFile(Box::new(input.value)),
    };
    values.push(BoundScalarWithWindow {
        value: wrapped,
        presence: WindowPresence::Present,
    });
    Ok(())
}

/// Iteratively lower a written scalar expression and track its bottom-up `WindowPresence`.
pub(super) fn lower_scalar_with_window(
    value: &WrittenValue,
    env: &mut ConditionEnv<'_>,
) -> Result<BoundScalarWithWindow, PatternFault> {
    if let LeafScalarOutcome::Leaf(val) = conditions_leaf::lower_leaf_scalar(value, env)? {
        return Ok(BoundScalarWithWindow {
            value: val,
            presence: WindowPresence::Absent,
        });
    }
    let mut tasks = Vec::with_capacity(8_usize);
    let mut values: Vec<BoundScalarWithWindow> = Vec::with_capacity(8_usize);
    schedule_compound(value, &mut tasks)?;
    while let Some(task) = tasks.pop() {
        match task {
            ScalarTask::Eval(node) => match conditions_leaf::lower_leaf_scalar(node, env)? {
                LeafScalarOutcome::Leaf(val) => values.push(BoundScalarWithWindow {
                    value: val,
                    presence: WindowPresence::Absent,
                }),
                LeafScalarOutcome::Compound => schedule_compound(node, &mut tasks)?,
            },
            ScalarTask::CheckTupleItem => {
                let Some(entry) = values.last() else {
                    return Err(PatternFault::Element);
                };
                if !matches!(
                    scalar_domain::classify_domain(&entry.value),
                    ScalarDomain::Text | ScalarDomain::Number
                ) || matches!(entry.value, MatchValue::ByteSet(_))
                {
                    return Err(PatternFault::Element);
                }
            }
            ScalarTask::FinishTuple(count) => {
                let start = values.len().saturating_sub(count.0);
                let mut presence = WindowPresence::Absent;
                let lowered: Vec<MatchValue> = values
                    .drain(start..)
                    .map(|entry| {
                        presence = merge_presence(presence, entry.presence);
                        entry.value
                    })
                    .collect();
                values.push(BoundScalarWithWindow {
                    value: MatchValue::Tuple(lowered),
                    presence,
                });
            }
            ScalarTask::CheckTextArg => {
                let Some(entry) = values.last() else {
                    return Err(PatternFault::Element);
                };
                if scalar_domain::classify_domain(&entry.value) != ScalarDomain::Text {
                    return Err(PatternFault::Element);
                }
            }
            ScalarTask::FinishConcat(count) => {
                let start = values.len().saturating_sub(count.0);
                let Some(combined) =
                    values
                        .drain(start..)
                        .reduce(|acc, next| BoundScalarWithWindow {
                            value: MatchValue::Concat(Box::new(acc.value), Box::new(next.value)),
                            presence: merge_presence(acc.presence, next.presence),
                        })
                else {
                    return Err(PatternFault::Element);
                };
                values.push(combined);
            }
            ScalarTask::FinishBinary(op) => finish_binary(op, &mut values)?,
            ScalarTask::FinishStream(kind) => finish_stream(kind, &mut values)?,
            ScalarTask::FinishTextUnary(kind) => finish_text_unary(kind, &mut values)?,
            ScalarTask::FinishTextWithArg(kind, arg) => {
                let Some(input) = values.pop() else {
                    return Err(PatternFault::Element);
                };
                let wrapped = conditions_leaf::bind_text_with_arg(kind, input.value, arg)?;
                values.push(BoundScalarWithWindow {
                    value: wrapped,
                    presence: input.presence,
                });
            }
        }
    }
    values.pop().ok_or(PatternFault::Element)
}

/// Lower a written scalar expression bound to dense capture slots.
pub(super) fn lower_scalar(
    value: &WrittenValue,
    env: &mut ConditionEnv<'_>,
) -> Result<MatchValue, PatternFault> {
    Ok(lower_scalar_with_window(value, env)?.value)
}

/// Lower one written extraction scalar expression paired with its compile-time `ScalarDomain`.
pub(super) fn lower_extract_scalar(
    value: &WrittenValue,
    env: &mut ConditionEnv<'_>,
) -> Result<LoweredScalar, PatternFault> {
    let bound = lower_scalar(value, env)?;
    let domain = scalar_domain::classify_domain(&bound);
    Ok(LoweredScalar {
        value: bound,
        domain,
    })
}
