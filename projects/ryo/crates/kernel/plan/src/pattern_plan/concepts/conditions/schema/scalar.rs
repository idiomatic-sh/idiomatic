//! Iterative lowering of written scalar expressions with O(1) bottom-up window presence tracking.

mod leaf;

use self::leaf::{finish_text_with_arg, try_lower_leaf_scalar};
use super::ConditionEnv;
use crate::pattern_plan::constants as words;
use crate::pattern_plan::schema::ScalarDomain;
use crate::pattern_plan::types::{MatchProperty, MatchValue, PatternFault};
use ryo_relations::description::types::SyntaxProperty;
use ryo_ryoql::pattern::types::WrittenValue;
use ryo_ryoql::query_tokens::types::WordText;
use std::ops::ControlFlow;

/// Whether a scalar expression contains any window or file-stream aggregate.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WindowPresence {
    /// Pure row-local expression.
    Absent,
    /// Contains a window or file-stream aggregate.
    Present,
}

impl WindowPresence {
    /// Combine two child window-presence flags in O(1).
    const fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Absent, Self::Absent) => Self::Absent,
            (Self::Present, _) | (_, Self::Present) => Self::Present,
        }
    }
}

/// Validate one non-tuple scalar expression for window/stream lifting without re-walking subtrees.
fn check_leaf_stream_eligible(value: &MatchValue) -> Result<(), PatternFault> {
    if ScalarDomain::from(value) == ScalarDomain::Expression
        || matches!(
            value,
            MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Path(_)
                | MatchValue::Read(_, MatchProperty::Fact(SyntaxProperty::FlowPath))
        )
    {
        return Err(PatternFault::Element);
    }
    Ok(())
}

/// Validate that `(value, presence)` is a non-nested numeric or text scalar eligible for window/stream lifting.
pub(super) fn check_stream_eligible(
    value: &MatchValue,
    presence: WindowPresence,
) -> Result<(), PatternFault> {
    if presence == WindowPresence::Present {
        return Err(PatternFault::Element);
    }
    if let MatchValue::Tuple(items) = value {
        if items.len() < 2 {
            return Err(PatternFault::Element);
        }
        for item in items {
            if matches!(item, MatchValue::Tuple(_)) {
                return Err(PatternFault::Element);
            }
            check_leaf_stream_eligible(item)?;
        }
        return Ok(());
    }
    check_leaf_stream_eligible(value)
}

/// Arithmetic binary operator lowered from `WrittenValue::Add` / `Subtract`.
#[derive(Clone, Copy)]
enum BinaryArith {
    /// Numeric addition.
    Add,
    /// Numeric subtraction.
    Subtract,
}

/// File-stream scalar call variant.
#[derive(Clone, Copy)]
enum StreamCallKind {
    /// Lower `first_in_file(expr)`.
    First,
    /// Lower `prev_in_file(expr)`.
    Prev,
    /// Lower `prior_count_in_file(expr)`.
    PriorCount,
    /// Lower `count_in_file(expr)`.
    Count,
}

/// Unary text transformation call variant.
#[derive(Clone, Copy)]
enum TextUnaryKind {
    /// Lower `len(expr)`.
    CharLen,
    /// Lower `lower(expr)`.
    Lower,
    /// Lower `natural_key(expr)`.
    NaturalKey,
}

/// Text call taking one expression argument and one string literal argument.
#[derive(Clone, Copy)]
enum TextArgKind {
    /// Lower `strip_prefix(expr, literal)`.
    StripPrefix,
    /// Lower `strip_suffix(expr, literal)`.
    StripSuffix,
    /// Lower `count_matches(expr, pattern)`.
    CountMatches,
    /// Lower `distinct_matches(expr, pattern)`.
    DistinctMatches,
}

/// Worklist instruction for iterative `BoundScalar` lowering.
#[derive(Clone, Copy)]
enum ScalarTask<'a> {
    /// Lower one `WrittenValue` node and push its result onto the value stack.
    Eval(&'a WrittenValue),
    /// Validate that the top-of-stack tuple item is a scalar text or number.
    CheckTupleItem,
    /// Pop `count` validated tuple items and build `MatchValue::Tuple`.
    FinishTuple(usize),
    /// Validate that the top-of-stack `concat` argument has `ScalarDomain::Text`.
    CheckTextArg,
    /// Pop `count` validated text arguments and left-fold `MatchValue::Concat`.
    FinishConcat(usize),
    /// Pop two numeric operands and build `Add` or `Subtract`.
    FinishBinary(BinaryArith),
    /// Pop one stream-eligible operand and wrap in a file-stream aggregate.
    FinishStream(StreamCallKind),
    /// Pop one text operand and wrap in `CharLen`, `Lower`, or `NaturalKey`.
    FinishTextUnary(TextUnaryKind),
    /// Pop one text operand and wrap with a literal byte argument.
    FinishTextWithArg(TextArgKind, &'a WordText),
}

/// Cohesive worklist lowerer for iterative scalar expression compilation.
struct ScalarLowerer<'a, 'b> {
    /// Mutable lowering environment.
    env: &'a mut ConditionEnv<'b>,
    /// Explicit traversal worklist.
    tasks: Vec<ScalarTask<'a>>,
    /// Evaluated post-order values paired with O(1) bottom-up `WindowPresence`.
    values: Vec<(MatchValue, WindowPresence)>,
}

impl<'a> ScalarLowerer<'a, '_> {
    /// Schedule non-leaf child evaluation tasks onto `self.tasks`.
    fn schedule_compound(&mut self, value: &'a WrittenValue) -> Result<(), PatternFault> {
        match value {
            WrittenValue::Tuple(items) => {
                if items.len() < 2 {
                    return Err(PatternFault::Element);
                }
                self.tasks.push(ScalarTask::FinishTuple(items.len()));
                self.tasks.extend(
                    items
                        .iter()
                        .rev()
                        .flat_map(|item| [ScalarTask::CheckTupleItem, ScalarTask::Eval(item)]),
                );
            }
            WrittenValue::Add(lhs, rhs) => {
                self.tasks.push(ScalarTask::FinishBinary(BinaryArith::Add));
                self.tasks.push(ScalarTask::Eval(rhs));
                self.tasks.push(ScalarTask::Eval(lhs));
            }
            WrittenValue::Subtract(lhs, rhs) => {
                self.tasks
                    .push(ScalarTask::FinishBinary(BinaryArith::Subtract));
                self.tasks.push(ScalarTask::Eval(rhs));
                self.tasks.push(ScalarTask::Eval(lhs));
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
                    self.tasks.push(ScalarTask::FinishStream(kind));
                    self.tasks.push(ScalarTask::Eval(source));
                }
                (words::CONCAT, [_, rest @ ..]) if !rest.is_empty() => {
                    self.tasks.push(ScalarTask::FinishConcat(args.len()));
                    self.tasks.extend(
                        args.iter()
                            .rev()
                            .flat_map(|arg| [ScalarTask::CheckTextArg, ScalarTask::Eval(arg)]),
                    );
                }
                (
                    words::STRIP_PREFIX | words::STRIP_SUFFIX,
                    [source, WrittenValue::Bytes(prefix)],
                ) => {
                    let kind = if function.as_ref() == words::STRIP_PREFIX {
                        TextArgKind::StripPrefix
                    } else {
                        TextArgKind::StripSuffix
                    };
                    self.tasks.push(ScalarTask::FinishTextWithArg(kind, prefix));
                    self.tasks.push(ScalarTask::Eval(source));
                }
                (words::LEN | words::LOWER | words::NATURAL_KEY, [source]) => {
                    let kind = match function.as_ref() {
                        words::LEN => TextUnaryKind::CharLen,
                        words::LOWER => TextUnaryKind::Lower,
                        _ => TextUnaryKind::NaturalKey,
                    };
                    self.tasks.push(ScalarTask::FinishTextUnary(kind));
                    self.tasks.push(ScalarTask::Eval(source));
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
                    self.tasks
                        .push(ScalarTask::FinishTextWithArg(kind, pattern));
                    self.tasks.push(ScalarTask::Eval(source));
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

    /// Pop two numeric operands and combine them as `Add` or `Subtract`.
    fn finish_binary(&mut self, op: BinaryArith) -> Result<(), PatternFault> {
        let Some((right, right_pres)) = self.values.pop() else {
            return Err(PatternFault::Element);
        };
        let Some((left, left_pres)) = self.values.pop() else {
            return Err(PatternFault::Element);
        };
        if ScalarDomain::from(&left) != ScalarDomain::Number
            || ScalarDomain::from(&right) != ScalarDomain::Number
        {
            return Err(PatternFault::Element);
        }
        let combined = match op {
            BinaryArith::Add => MatchValue::Add(Box::new(left), Box::new(right)),
            BinaryArith::Subtract => MatchValue::Subtract(Box::new(left), Box::new(right)),
        };
        self.values.push((combined, left_pres.merge(right_pres)));
        Ok(())
    }

    /// Pop one text operand and wrap in `CharLen`, `Lower`, or `NaturalKey`.
    fn finish_text_unary(&mut self, kind: TextUnaryKind) -> Result<(), PatternFault> {
        let Some((input, presence)) = self.values.pop() else {
            return Err(PatternFault::Element);
        };
        if ScalarDomain::from(&input) != ScalarDomain::Text {
            return Err(PatternFault::Element);
        }
        let wrapped = match kind {
            TextUnaryKind::CharLen => MatchValue::CharLen(Box::new(input)),
            TextUnaryKind::Lower => MatchValue::Lower(Box::new(input)),
            TextUnaryKind::NaturalKey => MatchValue::NaturalKey(Box::new(input)),
        };
        self.values.push((wrapped, presence));
        Ok(())
    }

    /// Execute the iterative lowering worklist to completion.
    fn run(mut self) -> Result<(MatchValue, WindowPresence), PatternFault> {
        while let Some(task) = self.tasks.pop() {
            match task {
                ScalarTask::Eval(node) => {
                    if let ControlFlow::Break(result) = try_lower_leaf_scalar(node, self.env) {
                        self.values.push((result?, WindowPresence::Absent));
                    } else {
                        self.schedule_compound(node)?;
                    }
                }
                ScalarTask::CheckTupleItem => {
                    let Some((bound_item, _)) = self.values.last() else {
                        return Err(PatternFault::Element);
                    };
                    if !matches!(
                        ScalarDomain::from(bound_item),
                        ScalarDomain::Text | ScalarDomain::Number
                    ) || matches!(bound_item, MatchValue::ByteSet(_))
                    {
                        return Err(PatternFault::Element);
                    }
                }
                ScalarTask::FinishTuple(count) => {
                    let start = self.values.len().saturating_sub(count);
                    let mut presence = WindowPresence::Absent;
                    let lowered: Vec<MatchValue> = self
                        .values
                        .drain(start..)
                        .map(|(item, item_presence)| {
                            presence = presence.merge(item_presence);
                            item
                        })
                        .collect();
                    self.values.push((MatchValue::Tuple(lowered), presence));
                }
                ScalarTask::CheckTextArg => {
                    let Some((arg, _)) = self.values.last() else {
                        return Err(PatternFault::Element);
                    };
                    if ScalarDomain::from(arg) != ScalarDomain::Text {
                        return Err(PatternFault::Element);
                    }
                }
                ScalarTask::FinishConcat(count) => {
                    let start = self.values.len().saturating_sub(count);
                    let Some((combined, presence)) =
                        self.values
                            .drain(start..)
                            .reduce(|(acc, acc_pres), (next, next_pres)| {
                                (
                                    MatchValue::Concat(Box::new(acc), Box::new(next)),
                                    acc_pres.merge(next_pres),
                                )
                            })
                    else {
                        return Err(PatternFault::Element);
                    };
                    self.values.push((combined, presence));
                }
                ScalarTask::FinishBinary(op) => self.finish_binary(op)?,
                ScalarTask::FinishStream(kind) => {
                    let Some((input, presence)) = self.values.pop() else {
                        return Err(PatternFault::Element);
                    };
                    check_stream_eligible(&input, presence)?;
                    let wrapped = match kind {
                        StreamCallKind::First => MatchValue::FirstInFile(Box::new(input)),
                        StreamCallKind::Prev => MatchValue::PrevInFile(Box::new(input)),
                        StreamCallKind::PriorCount => MatchValue::PriorCountInFile(Box::new(input)),
                        StreamCallKind::Count => MatchValue::CountInFile(Box::new(input)),
                    };
                    self.values.push((wrapped, WindowPresence::Present));
                }
                ScalarTask::FinishTextUnary(kind) => self.finish_text_unary(kind)?,
                ScalarTask::FinishTextWithArg(kind, arg) => {
                    let Some((input, presence)) = self.values.pop() else {
                        return Err(PatternFault::Element);
                    };
                    let wrapped = finish_text_with_arg(kind, input, arg)?;
                    self.values.push((wrapped, presence));
                }
            }
        }
        self.values.pop().ok_or(PatternFault::Element)
    }
}

/// Lowered scalar expression bound to dense capture slots.
pub(crate) struct BoundScalar(pub(crate) MatchValue);

impl BoundScalar {
    /// Lower `value` and return both the bound `MatchValue` and its bottom-up `WindowPresence`.
    pub(super) fn lower_with_window(
        value: &WrittenValue,
        env: &mut ConditionEnv<'_>,
    ) -> Result<(MatchValue, WindowPresence), PatternFault> {
        if let ControlFlow::Break(result) = try_lower_leaf_scalar(value, env) {
            return result.map(|val| (val, WindowPresence::Absent));
        }
        let mut lowerer = ScalarLowerer {
            env,
            tasks: Vec::with_capacity(8_usize),
            values: Vec::with_capacity(8_usize),
        };
        lowerer.schedule_compound(value)?;
        lowerer.run()
    }
}

impl TryFrom<(&WrittenValue, &mut ConditionEnv<'_>)> for BoundScalar {
    type Error = PatternFault;

    fn try_from((value, env): (&WrittenValue, &mut ConditionEnv<'_>)) -> Result<Self, Self::Error> {
        Self::lower_with_window(value, env).map(|(val, _)| Self(val))
    }
}
