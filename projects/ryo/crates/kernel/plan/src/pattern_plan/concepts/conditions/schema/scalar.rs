//! Iterative lowering of written scalar expressions and window series.

use super::{AssignedSlot, ConditionEnv};
use crate::pattern_plan::concepts::properties::schema::{ResolvedTupleSet, ResolvedWordSet};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::schema::{BoundProperty, ScalarDomain};
use crate::pattern_plan::types::{MatchProperty, MatchValue, PatternFault, Series};
use rustc_hash::FxHashMap;
use ryo_relations::description::types::SyntaxProperty;
use ryo_ryoql::pattern::types::WrittenValue;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::KindBits;
use std::ops::ControlFlow;

/// Whether a scalar expression contains any window or file-stream aggregate.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowPresence {
    /// Pure row-local expression.
    Absent,
    /// Contains a window or file-stream aggregate.
    Present,
}

impl From<&MatchValue> for WindowPresence {
    fn from(value: &MatchValue) -> Self {
        let mut stack = vec![value];
        while let Some(cur) = stack.pop() {
            match cur {
                MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_)
                | MatchValue::FirstInFile(_)
                | MatchValue::PrevInFile(_)
                | MatchValue::PriorCountInFile(_)
                | MatchValue::CountInFile(_) => return Self::Present,
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::CountMatches(inner, _)
                | MatchValue::DistinctMatches(inner, _) => stack.push(inner),
                MatchValue::Tuple(items) => stack.extend(items.iter()),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(lhs);
                    stack.push(rhs);
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..) => {}
            }
        }
        Self::Absent
    }
}

/// Validate one non-tuple scalar expression for window/stream lifting.
fn check_scalar_stream_eligible(value: &MatchValue) -> Result<(), PatternFault> {
    if WindowPresence::from(value) == WindowPresence::Present
        || ScalarDomain::from(value) == ScalarDomain::Expression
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

/// Proof that an expression is a non-nested numeric or text scalar eligible for window/stream lifting.
struct StreamEligible;

impl TryFrom<&MatchValue> for StreamEligible {
    type Error = PatternFault;

    fn try_from(value: &MatchValue) -> Result<Self, Self::Error> {
        if let MatchValue::Tuple(items) = value {
            if items.len() < 2 {
                return Err(PatternFault::Element);
            }
            for item in items {
                if matches!(item, MatchValue::Tuple(_)) {
                    return Err(PatternFault::Element);
                }
                check_scalar_stream_eligible(item)?;
            }
            return Ok(Self);
        }
        check_scalar_stream_eligible(value)?;
        Ok(Self)
    }
}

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

/// Resolve one node kind word via a pre-indexed kind table.
fn resolve_node_kind_in_map(
    kind_map: &FxHashMap<&str, usize>,
    word: &WordText,
    node_count: Count,
) -> Result<KindBits, PatternFault> {
    let Some(&index) = kind_map.get(word.as_ref()) else {
        return Err(PatternFault::Kind(word.clone()));
    };
    if index >= usize::from(node_count) {
        return Err(PatternFault::Element);
    }
    let Ok(code) = u16::try_from(index) else {
        return Err(PatternFault::Range);
    };
    Ok(KindBits::from(code))
}

/// Resolved sorted node-kind list for `ancestor_count` / `child_count`.
struct BoundKindList(Vec<KindBits>);

impl TryFrom<(&[WrittenValue], &ConditionEnv<'_>)> for BoundKindList {
    type Error = PatternFault;

    fn try_from((items, env): (&[WrittenValue], &ConditionEnv<'_>)) -> Result<Self, Self::Error> {
        let kind_map: FxHashMap<&str, usize> = env
            .vocabulary
            .kinds
            .iter()
            .enumerate()
            .rev()
            .map(|(index, kind)| (kind.as_ref(), index))
            .collect();
        let mut kinds = Vec::with_capacity(items.len());
        for item in items {
            let WrittenValue::Bytes(word) = item else {
                return Err(PatternFault::Element);
            };
            kinds.push(resolve_node_kind_in_map(&kind_map, word, env.node_count)?);
        }
        kinds.sort_unstable();
        kinds.dedup();
        Ok(Self(kinds))
    }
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

/// Lower a leaf `WrittenValue` directly when it requires no child expression evaluation.
fn try_lower_leaf_scalar(
    value: &WrittenValue,
    env: &mut ConditionEnv<'_>,
) -> ControlFlow<Result<MatchValue, PatternFault>> {
    match value {
        WrittenValue::Path(_) | WrittenValue::NumberSet(_) => {
            ControlFlow::Break(Err(PatternFault::Element))
        }
        WrittenValue::Param(name) => {
            ControlFlow::Break(Err(PatternFault::Definition(name.clone())))
        }
        WrittenValue::Bytes(text) => ControlFlow::Break(Ok(MatchValue::Bytes(text.clone()))),
        WrittenValue::ByteSet(word_set) => ControlFlow::Break(
            ResolvedWordSet::try_from((env.consts, word_set))
                .map(|ResolvedWordSet(values)| MatchValue::ByteSet(values)),
        ),
        WrittenValue::TupleSet(tuple_set) => ControlFlow::Break(
            ResolvedTupleSet::try_from((env.consts, tuple_set))
                .map(|ResolvedTupleSet(rows)| MatchValue::TupleSet(rows)),
        ),
        WrittenValue::Number(number) => ControlFlow::Break(Ok(MatchValue::Number(*number))),
        WrittenValue::Property(name, word) => {
            ControlFlow::Break(BoundProperty::try_from(word).map(|BoundProperty(prop)| {
                MatchValue::Read(
                    AssignedSlot::from((&mut *env.names, env.aliases, name)).0,
                    prop,
                )
            }))
        }
        WrittenValue::Call(function, args) => match (function.as_ref(), args.as_slice()) {
            (
                words::BETWEEN,
                [
                    WrittenValue::Property(lhs, first),
                    WrittenValue::Property(rhs, last),
                ],
            ) if first.as_ref() == words::TEXT && last.as_ref() == words::TEXT => {
                let left_slot = AssignedSlot::from((&mut *env.names, env.aliases, lhs)).0;
                let right_slot = AssignedSlot::from((&mut *env.names, env.aliases, rhs)).0;
                ControlFlow::Break(Ok(MatchValue::Between(left_slot, right_slot)))
            }
            (words::LEADING_GAP | words::TRAILING_GAP, [WrittenValue::Property(bind, prop)])
                if prop.as_ref() == words::TEXT =>
            {
                let slot = AssignedSlot::from((&mut *env.names, env.aliases, bind)).0;
                ControlFlow::Break(Ok(if function.as_ref() == words::LEADING_GAP {
                    MatchValue::LeadingGap(slot)
                } else {
                    MatchValue::TrailingGap(slot)
                }))
            }
            (
                words::ANCESTOR_COUNT | words::CHILD_COUNT,
                [WrittenValue::Property(bind, prop), rest @ ..],
            ) if prop.as_ref() == words::TEXT && !rest.is_empty() => {
                let kinds = match BoundKindList::try_from((rest, &*env)) {
                    Ok(BoundKindList(list)) => list,
                    Err(err) => return ControlFlow::Break(Err(err)),
                };
                let slot = AssignedSlot::from((&mut *env.names, env.aliases, bind)).0;
                ControlFlow::Break(Ok(if function.as_ref() == words::ANCESTOR_COUNT {
                    MatchValue::AncestorCount(slot, kinds)
                } else {
                    MatchValue::ChildCount(slot, kinds)
                }))
            }
            _ => ControlFlow::Continue(()),
        },
        WrittenValue::Tuple(_) | WrittenValue::Add(..) | WrittenValue::Subtract(..) => {
            ControlFlow::Continue(())
        }
    }
}

/// Schedule non-leaf child evaluation tasks onto `tasks`.
fn schedule_compound_scalar<'a>(
    value: &'a WrittenValue,
    tasks: &mut Vec<ScalarTask<'a>>,
) -> Result<(), PatternFault> {
    match value {
        WrittenValue::Tuple(items) => {
            if items.len() < 2 {
                return Err(PatternFault::Element);
            }
            tasks.push(ScalarTask::FinishTuple(items.len()));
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
                tasks.push(ScalarTask::FinishConcat(args.len()));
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

/// Complete a `FinishTextWithArg` task outside the main loop.
fn finish_text_with_arg(
    kind: TextArgKind,
    input: MatchValue,
    arg: &WordText,
) -> Result<MatchValue, PatternFault> {
    if ScalarDomain::from(&input) != ScalarDomain::Text {
        return Err(PatternFault::Element);
    }
    Ok(match kind {
        TextArgKind::StripPrefix => MatchValue::StripPrefix(Box::new(input), arg.clone()),
        TextArgKind::StripSuffix => MatchValue::StripSuffix(Box::new(input), arg.clone()),
        TextArgKind::CountMatches => MatchValue::CountMatches(Box::new(input), arg.clone()),
        TextArgKind::DistinctMatches => MatchValue::DistinctMatches(Box::new(input), arg.clone()),
    })
}

/// Execute one popped `ScalarTask` against the iterative evaluation stacks.
fn run_scalar_task<'a>(
    task: ScalarTask<'a>,
    env: &mut ConditionEnv<'_>,
    tasks: &mut Vec<ScalarTask<'a>>,
    values: &mut Vec<MatchValue>,
) -> Result<(), PatternFault> {
    match task {
        ScalarTask::Eval(node) => {
            if let ControlFlow::Break(result) = try_lower_leaf_scalar(node, env) {
                values.push(result?);
            } else {
                schedule_compound_scalar(node, tasks)?;
            }
        }
        ScalarTask::CheckTupleItem => {
            let Some(bound_item) = values.last() else {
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
            let start = values.len().saturating_sub(count);
            let lowered: Vec<MatchValue> = values.drain(start..).collect();
            values.push(MatchValue::Tuple(lowered));
        }
        ScalarTask::CheckTextArg => {
            let Some(arg) = values.last() else {
                return Err(PatternFault::Element);
            };
            if ScalarDomain::from(arg) != ScalarDomain::Text {
                return Err(PatternFault::Element);
            }
        }
        ScalarTask::FinishConcat(count) => {
            let start = values.len().saturating_sub(count);
            let Some(combined) = values
                .drain(start..)
                .reduce(|acc, next| MatchValue::Concat(Box::new(acc), Box::new(next)))
            else {
                return Err(PatternFault::Element);
            };
            values.push(combined);
        }
        ScalarTask::FinishBinary(op) => {
            let Some(right) = values.pop() else {
                return Err(PatternFault::Element);
            };
            let Some(left) = values.pop() else {
                return Err(PatternFault::Element);
            };
            if ScalarDomain::from(&left) != ScalarDomain::Number
                || ScalarDomain::from(&right) != ScalarDomain::Number
            {
                return Err(PatternFault::Element);
            }
            values.push(match op {
                BinaryArith::Add => MatchValue::Add(Box::new(left), Box::new(right)),
                BinaryArith::Subtract => MatchValue::Subtract(Box::new(left), Box::new(right)),
            });
        }
        ScalarTask::FinishStream(kind) => {
            let Some(input) = values.pop() else {
                return Err(PatternFault::Element);
            };
            let StreamEligible = StreamEligible::try_from(&input)?;
            values.push(match kind {
                StreamCallKind::First => MatchValue::FirstInFile(Box::new(input)),
                StreamCallKind::Prev => MatchValue::PrevInFile(Box::new(input)),
                StreamCallKind::PriorCount => MatchValue::PriorCountInFile(Box::new(input)),
                StreamCallKind::Count => MatchValue::CountInFile(Box::new(input)),
            });
        }
        ScalarTask::FinishTextUnary(kind) => {
            let Some(input) = values.pop() else {
                return Err(PatternFault::Element);
            };
            if ScalarDomain::from(&input) != ScalarDomain::Text {
                return Err(PatternFault::Element);
            }
            values.push(match kind {
                TextUnaryKind::CharLen => MatchValue::CharLen(Box::new(input)),
                TextUnaryKind::Lower => MatchValue::Lower(Box::new(input)),
                TextUnaryKind::NaturalKey => MatchValue::NaturalKey(Box::new(input)),
            });
        }
        ScalarTask::FinishTextWithArg(kind, arg) => {
            let Some(input) = values.pop() else {
                return Err(PatternFault::Element);
            };
            values.push(finish_text_with_arg(kind, input, arg)?);
        }
    }
    Ok(())
}

/// Lowered scalar expression bound to dense capture slots.
pub(crate) struct BoundScalar(pub(crate) MatchValue);

impl TryFrom<(&WrittenValue, &mut ConditionEnv<'_>)> for BoundScalar {
    type Error = PatternFault;

    fn try_from((value, env): (&WrittenValue, &mut ConditionEnv<'_>)) -> Result<Self, Self::Error> {
        if let ControlFlow::Break(result) = try_lower_leaf_scalar(value, env) {
            return result.map(Self);
        }
        let mut tasks = Vec::new();
        schedule_compound_scalar(value, &mut tasks)?;
        let mut values = Vec::new();
        while let Some(task) = tasks.pop() {
            run_scalar_task(task, env, &mut tasks, &mut values)?;
        }
        values.pop().map(Self).ok_or(PatternFault::Element)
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

/// Lower one leaf (non-`Subtract`, non-`prior_max`) window series node.
fn lower_leaf_series(
    value: &WrittenValue,
    env: &mut ConditionEnv<'_>,
) -> Result<Series, PatternFault> {
    if let WrittenValue::Property(..) = value {
        let column = BoundScalar::try_from((value, &mut *env))?.0;
        if let MatchValue::Read(slot, MatchProperty::Start) = column {
            return Ok(Series::Start(slot));
        }
        if ScalarDomain::from(&column) == ScalarDomain::Number
            && let MatchValue::Read(slot, MatchProperty::Fact(field)) = column
        {
            return Ok(Series::Column(slot, field));
        }
        let StreamEligible = StreamEligible::try_from(&column)?;
        return Ok(Series::Value(Box::new(column)));
    }
    let scalar = BoundScalar::try_from((value, env))?.0;
    let StreamEligible = StreamEligible::try_from(&scalar)?;
    Ok(Series::Value(Box::new(scalar)))
}

/// Window series (numeric or text) bound to dense capture slots.
pub(super) struct BoundSeries(pub(super) Series);

impl TryFrom<(&WrittenValue, &mut ConditionEnv<'_>)> for BoundSeries {
    type Error = PatternFault;

    fn try_from((value, env): (&WrittenValue, &mut ConditionEnv<'_>)) -> Result<Self, Self::Error> {
        let mut tasks = vec![SeriesTask::Eval(value)];
        let mut results = Vec::new();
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
                    } else {
                        results.push(lower_leaf_series(node, env)?);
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
