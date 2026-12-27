//! Pure window-aggregate, file-preorder stream, and row-classification helpers for `evaluator`.

use super::super::types::{
    EvalInt, EvalReject, FactEntry, FactRow, PriorBest, Scalar, WindowValue,
};
use super::condition;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::internal::AncCountQuery;
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup, FileContext, SourceBytes,
    StructuralHit,
};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Count, Flag, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::cmp::Ordering;
use std::collections::BTreeSet;

/// Owned byte key stored inside a `StreamKey`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct StreamBytes(Box<[u8]>);

/// Hashable scalar key for file-stream counting and distinct aggregates.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum StreamKey {
    /// Integer key.
    Number(EvalInt),
    /// Byte-sequence key.
    Bytes(StreamBytes),
}

/// Preorder sort key ordering rows by ascending start offset and descending end offset.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PreorderKey {
    /// Start byte offset of slot 0.
    start: Offset,
    /// Bitwise-inverted end offset so wider spans precede narrower ones at the same start.
    inv_end: Offset,
}

/// Precomputed group-window values for one condition in a window group.
pub(super) enum GroupWinResult<'a> {
    /// Classic single integer window aggregate.
    Int(WindowValue<'a>),
    /// General sequence of evaluated scalar window aggregates.
    Scalars {
        /// Condition owning these precomputed window values.
        cond: &'a CompiledCondition,
        /// Evaluated window values in traversal order.
        values: Vec<Result<Scalar<'static>, EvalReject>>,
    },
}

/// Per-slot state maintained while streaming file-ordered rows through a file-stream operator.
pub(super) enum StreamSlotState<'a> {
    /// Value of the inner expression evaluated on the first row in file order.
    First {
        /// Cached first-row scalar result.
        value: Result<Scalar<'static>, EvalReject>,
    },
    /// Rolling previous-row value for `PrevInFile`.
    Prev {
        /// Inner expression evaluated per row.
        inner: &'a MatchValue,
        /// Inline regex table for `inner`.
        expr_regexes: &'a [CompiledRegex],
        /// Starting regex cursor offset for `inner`.
        rx_offset: Count,
        /// Value observed on the previous row.
        prev: Result<Scalar<'static>, EvalReject>,
    },
    /// Running count of prior occurrences per key for `PriorCountInFile`.
    PriorCount {
        /// Inner expression evaluated per row.
        inner: &'a MatchValue,
        /// Inline regex table for `inner`.
        expr_regexes: &'a [CompiledRegex],
        /// Starting regex cursor offset for `inner`.
        rx_offset: Count,
        /// Counts observed strictly before the current row.
        seen: FxHashMap<StreamKey, EvalInt>,
    },
    /// Precomputed total occurrences per key across the file for `CountInFile`.
    TotalCount {
        /// Inner expression evaluated per row.
        inner: &'a MatchValue,
        /// Inline regex table for `inner`.
        expr_regexes: &'a [CompiledRegex],
        /// Starting regex cursor offset for `inner`.
        rx_offset: Count,
        /// Total counts across all surviving rows in the file.
        totals: FxHashMap<StreamKey, EvalInt>,
    },
}

/// Half-open index range into the per-row stream-slot value buffer for one condition.
#[derive(Clone, Copy)]
pub(super) struct CondSlotRange {
    /// Inclusive starting index.
    pub(super) start: Count,
    /// Exclusive ending index.
    pub(super) end: Count,
}

/// Borrowed file context shared across stream and group-window evaluations.
#[derive(Clone, Copy)]
pub(super) struct StreamEnv<'a> {
    /// File path and attribute metadata.
    pub(super) file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub(super) src: SourceBytes<'a>,
    /// Physical line-start byte offsets when required.
    pub(super) starts: &'a [Count],
    /// Clause-level deduplicated `ancestor_count(slot, kinds)` query descriptors.
    pub(super) anc_count_queries: &'a [AncCountQuery],
}

/// Return whether `expr` contains any group-window aggregate (`Maximum` or `DistinctCount`).
pub(super) fn has_group_window_expr(expr: &MatchValue) -> Flag {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Maximum(_) | MatchValue::DistinctCount(_) => return Flag::Raised,
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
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
    Flag::Lowered
}

/// Return whether `expr` contains any file-preorder stream operator.
pub(super) fn has_file_stream_expr(expr: &MatchValue) -> Flag {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => return Flag::Raised,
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
                stack.push(rhs);
                stack.push(lhs);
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
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    Flag::Lowered
}

/// Return whether either side of `cond` uses a file-stream operator.
pub(super) fn cond_has_file_stream(cond: &CompiledCondition) -> Flag {
    if has_file_stream_expr(&cond.condition.left) == Flag::Raised
        || has_file_stream_expr(&cond.condition.right) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether either side of `cond` uses a group-window operator.
pub(super) fn cond_has_group_win(cond: &CompiledCondition) -> Flag {
    if has_group_window_expr(&cond.condition.left) == Flag::Raised
        || has_group_window_expr(&cond.condition.right) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether any branch of `or_group` contains a file-stream condition.
pub(super) fn or_group_has_file_stream(or_group: &CompiledOrGroup) -> Flag {
    if or_group
        .0
        .iter()
        .flat_map(|branch| branch.iter())
        .any(|cond| cond_has_file_stream(cond) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether `clause` uses any file-stream condition or `or` group.
pub(super) fn clause_has_file_stream(clause: &CompiledClause) -> Flag {
    if clause
        .conditions
        .iter()
        .any(|cond| cond_has_file_stream(cond) == Flag::Raised)
        || clause
            .or_groups
            .iter()
            .any(|group| or_group_has_file_stream(group) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether `clause` contains any group-window condition.
pub(super) fn clause_has_group_win(clause: &CompiledClause) -> Flag {
    if clause
        .conditions
        .iter()
        .any(|cond| cond_has_group_win(cond) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether `clause` can run on the single-row fast path without row expansion or windows.
#[inline]
pub(super) fn is_simple_clause(clause: &CompiledClause) -> Flag {
    if clause.has_window != Flag::Lowered
        || clause
            .conditions
            .iter()
            .any(|cond| matches!(cond.condition.right, MatchValue::Path(_)))
        || clause
            .conditions
            .iter()
            .flat_map(|cond| cond.reads.iter())
            .any(|read| condition::is_collection_prop(read.property) == Flag::Raised)
    {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Partition hits stably in O(N) so clauses requiring CFG flow queries execute before non-CFG clauses.
pub(super) fn sort_cfg_hits_first<N>(clauses: &[CompiledClause], hits: &mut Vec<StructuralHit<N>>) {
    if !hits.iter().any(|hit| {
        clauses
            .get(hit.clause.0)
            .is_some_and(|clause| clause.needs_cfg == Flag::Raised)
    }) {
        return;
    }
    let mut cfg_hits = Vec::with_capacity(hits.len());
    let mut non_cfg_hits = Vec::new();
    for hit in hits.drain(..) {
        if clauses
            .get(hit.clause.0)
            .is_some_and(|clause| clause.needs_cfg == Flag::Raised)
        {
            cfg_hits.push(hit);
        } else {
            non_cfg_hits.push(hit);
        }
    }
    hits.extend(cfg_hits);
    hits.extend(non_cfg_hits);
}

/// Post-order evaluation step for iterative `eval_series` (zero recursion).
enum SeriesStep<'a> {
    /// Evaluate `series` and push its vector of values onto `vals`.
    Eval(&'a Series),
    /// Pop `(lhs, rhs)` from `vals` and push element-wise checked difference.
    CombineDiff,
    /// Pop `(values, keys)` from `vals` and push running prior maximum ordered by `keys`.
    CombinePriorMax,
}

/// Looks up the start byte offset of capture `slot` in one row's bounded binding list.
#[inline]
fn find_bound_start<N>(bindings: &[BoundSlot<N>], slot: Count) -> Result<EvalInt, EvalReject>
where
    N: Copy,
{
    let bound = bindings
        .iter()
        .find(|bound| bound.slot == slot)
        .ok_or(EvalReject::Undefined)?;
    Ok(EvalInt(i64::from(bound.start.0)))
}

/// Looks up one numeric fact `(slot, prop)` in one row's bounded fact list.
#[inline]
fn find_numeric_fact(
    facts: &[FactEntry],
    slot: Count,
    prop: SyntaxProperty,
) -> Result<EvalInt, EvalReject> {
    match facts
        .iter()
        .find(|fact| fact.slot == slot && fact.prop == prop)
    {
        Some(FactEntry {
            val: SyntaxValue::Number(num),
            ..
        }) => Ok(EvalInt(i64::from(*num))),
        _ => Err(EvalReject::Undefined),
    }
}

/// Evaluate one leaf `Series::Start` or `Series::Column` directly across `rows`.
fn eval_leaf_series<N>(series: &Series, rows: &[FactRow<N>]) -> Result<Vec<EvalInt>, EvalReject>
where
    N: Copy,
{
    let mut out = Vec::with_capacity(rows.len());
    match series {
        Series::Start(slot) => {
            for row in rows {
                out.push(find_bound_start(&row.bindings, *slot)?);
            }
            Ok(out)
        }
        Series::Column(slot, prop) => {
            for row in rows {
                out.push(find_numeric_fact(&row.facts, *slot, *prop)?);
            }
            Ok(out)
        }
        Series::Difference(..) | Series::PriorMax(..) | Series::Value(_) => {
            Err(EvalReject::Undefined)
        }
    }
}

/// Compute element-wise running prior maximum of `out` ordered by `keys` (preserving original order on ties).
fn apply_prior_max(mut out: Vec<EvalInt>, keys: Vec<EvalInt>) -> Vec<EvalInt> {
    let mut ordered: Vec<_> = keys.into_iter().enumerate().zip(out.iter_mut()).collect();
    ordered.sort_unstable_by_key(|&((idx, key), _)| (key, idx));
    let mut best = PriorBest::Unset;
    for (_, val) in ordered {
        let cur = *val;
        let prev = match best {
            PriorBest::Unset => cur,
            PriorBest::Max(max_val) => max_val,
        };
        *val = prev;
        best = PriorBest::Max(if cur.cmp(&prev) == Ordering::Greater {
            cur
        } else {
            prev
        });
    }
    out
}

/// Evaluate one classic integer window `Series` across a group of rows (iterative post-order stack).
pub(super) fn eval_series<N>(
    series: &Series,
    rows: &[FactRow<N>],
) -> Result<Vec<EvalInt>, EvalReject>
where
    N: Copy,
{
    let mut work = vec![SeriesStep::Eval(series)];
    let mut vals: Vec<Vec<EvalInt>> = Vec::with_capacity(2);
    while let Some(step) = work.pop() {
        match step {
            SeriesStep::Eval(cur) => match cur {
                Series::Start(_) | Series::Column(..) => vals.push(eval_leaf_series(cur, rows)?),
                Series::Difference(lhs, rhs) => {
                    work.push(SeriesStep::CombineDiff);
                    work.push(SeriesStep::Eval(rhs));
                    work.push(SeriesStep::Eval(lhs));
                }
                Series::PriorMax(values, keys) => {
                    work.push(SeriesStep::CombinePriorMax);
                    work.push(SeriesStep::Eval(keys));
                    work.push(SeriesStep::Eval(values));
                }
                Series::Value(_) => return Err(EvalReject::Undefined),
            },
            SeriesStep::CombineDiff => {
                let (Some(rhs), Some(lhs)) = (vals.pop(), vals.pop()) else {
                    return Err(EvalReject::Undefined);
                };
                let diff: Result<Vec<EvalInt>, EvalReject> = lhs
                    .into_iter()
                    .zip(rhs)
                    .map(|(left_val, right_val)| {
                        left_val
                            .0
                            .checked_sub(right_val.0)
                            .map(EvalInt)
                            .ok_or(EvalReject::Undefined)
                    })
                    .collect();
                vals.push(diff?);
            }
            SeriesStep::CombinePriorMax => {
                let (Some(keys), Some(values)) = (vals.pop(), vals.pop()) else {
                    return Err(EvalReject::Undefined);
                };
                vals.push(apply_prior_max(values, keys));
            }
        }
    }
    vals.pop().ok_or(EvalReject::Undefined)
}

/// Evaluate one classic integer group-window expression across `rows` (iterative spine descent).
pub(super) fn eval_win<N>(expr: &MatchValue, rows: &[FactRow<N>]) -> Result<EvalInt, EvalReject>
where
    N: Copy,
{
    let mut cur = expr;
    loop {
        match cur {
            MatchValue::Maximum(series) => {
                return eval_series(series, rows)?
                    .into_iter()
                    .max()
                    .ok_or(EvalReject::Undefined);
            }
            MatchValue::DistinctCount(series) => {
                let count = eval_series(series, rows)?
                    .into_iter()
                    .collect::<BTreeSet<_>>()
                    .len();
                let Ok(num) = i64::try_from(count) else {
                    return Err(EvalReject::Undefined);
                };
                return Ok(EvalInt(num));
            }
            MatchValue::Add(lhs, rhs) | MatchValue::Subtract(lhs, rhs) => {
                cur = if condition::has_window_expr(lhs) == Flag::Raised {
                    lhs
                } else {
                    rhs
                };
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::Tuple(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Concat(..)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => return Err(EvalReject::Undefined),
        }
    }
}

/// Convert an owned scalar into a hashable `StreamKey`.
pub(super) fn scalar_to_stream_key(val: Scalar<'static>) -> Result<StreamKey, EvalReject> {
    match val {
        Scalar::Number(num) => Ok(StreamKey::Number(num)),
        Scalar::Bytes(bytes) => Ok(StreamKey::Bytes(StreamBytes(
            bytes.0.into_owned().into_boxed_slice(),
        ))),
        Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
    }
}

/// Return whether `series` depends on arbitrary `Series::Value` expressions (iterative worklist).
fn series_uses_value(series: &Series) -> Flag {
    let mut stack = vec![series];
    while let Some(cur) = stack.pop() {
        match cur {
            Series::Value(_) => return Flag::Raised,
            Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            Series::Start(_) | Series::Column(..) => {}
        }
    }
    Flag::Lowered
}

/// Return whether `expr` can be evaluated by the classic integer window fast path (iterative).
pub(super) fn is_classic_int_window(expr: &MatchValue) -> Flag {
    let mut cur = expr;
    loop {
        match cur {
            MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                return if series_uses_value(series) == Flag::Lowered {
                    Flag::Raised
                } else {
                    Flag::Lowered
                };
            }
            MatchValue::Add(lhs, rhs) | MatchValue::Subtract(lhs, rhs) => {
                let left_win = has_group_window_expr(lhs) == Flag::Raised;
                let right_win = has_group_window_expr(rhs) == Flag::Raised;
                if left_win && !right_win {
                    cur = lhs;
                } else if right_win && !left_win {
                    cur = rhs;
                } else {
                    return Flag::Lowered;
                }
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::Tuple(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Concat(..)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => return Flag::Lowered,
        }
    }
}

/// Compute the preorder sort key for `row` based on capture slot 0.
pub(super) fn row_preorder_key<N>(row: &FactRow<N>) -> PreorderKey {
    match row.bindings.iter().find(|bound| bound.slot == Count(0)) {
        Some(slot0) => PreorderKey {
            start: slot0.start,
            inv_end: Offset(u32::MAX - slot0.end.0),
        },
        None => PreorderKey {
            start: Offset(u32::MAX),
            inv_end: Offset(u32::MAX),
        },
    }
}
