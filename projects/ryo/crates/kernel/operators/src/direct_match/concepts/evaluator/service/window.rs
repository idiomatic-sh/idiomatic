//! Pure window-aggregate, file-preorder stream, and row-classification helpers for `evaluator`.

use super::super::types::{
    EvalInt, EvalReject, FactEntry, FactRow, PriorBest, WinScalar, WindowValue,
};
use super::condition;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::internal::AncCountQuery;
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup, FileContext, SourceBytes,
    StructuralHit,
};
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Count, Flag, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::cmp::Ordering;
use std::collections::BTreeSet;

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
        values: Box<[Result<WinScalar, EvalReject>]>,
    },
}

/// Per-slot state maintained while streaming file-ordered rows through a file-stream operator.
pub(super) enum StreamSlotState<'a> {
    /// Value of the inner expression evaluated on the first row in file order.
    First {
        /// Cached first-row scalar result.
        value: Result<WinScalar, EvalReject>,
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
        prev: Result<WinScalar, EvalReject>,
    },
    /// Running count of prior occurrences per key for `PriorCountInFile`.
    PriorCount {
        /// Inner expression evaluated per row.
        inner: &'a MatchValue,
        /// Inline regex table for `inner`.
        expr_regexes: &'a [CompiledRegex],
        /// Starting regex cursor offset for `inner`.
        rx_offset: Count,
    },
    /// Precomputed total occurrences per key across the file for `CountInFile`.
    TotalCount {
        /// Inner expression evaluated per row.
        inner: &'a MatchValue,
        /// Inline regex table for `inner`.
        expr_regexes: &'a [CompiledRegex],
        /// Starting regex cursor offset for `inner`.
        rx_offset: Count,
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

/// Partition hits stably so clauses requiring CFG flow queries execute before non-CFG clauses.
pub(super) fn sort_cfg_hits_first<N>(clauses: &[CompiledClause], hits: &mut Vec<StructuralHit<N>>) {
    let cfg_count = hits
        .iter()
        .filter(|hit| {
            clauses
                .get(hit.clause.0)
                .is_some_and(|clause| clause.needs_cfg == Flag::Raised)
        })
        .count();
    if cfg_count == 0 || cfg_count == hits.len() {
        return;
    }
    let mut indexed: Vec<(u8, usize, StructuralHit<N>)> = hits
        .drain(..)
        .enumerate()
        .map(|(idx, hit)| {
            let is_cfg = clauses
                .get(hit.clause.0)
                .is_some_and(|clause| clause.needs_cfg == Flag::Raised);
            (u8::from(!is_cfg), idx, hit)
        })
        .collect();
    indexed.sort_unstable_by_key(|&(rank, idx, _)| (rank, idx));
    hits.extend(indexed.into_iter().map(|(_, _, hit)| hit));
}

/// Post-order evaluation step for iterative `eval_series` (zero recursion).
enum SeriesStep<'a> {
    /// Evaluate `series` and push its vector of values onto `buf`.
    Eval(&'a Series),
    /// Pop `(lhs, rhs)` slices from `buf` and write element-wise checked difference in place.
    CombineDiff,
    /// Pop `(values, keys)` slices from `buf` and write running prior maximum ordered by `keys`.
    CombinePriorMax,
}

/// Looks up the start byte offset of capture `slot` in one row's binding list (O(1) when dense).
#[inline]
fn find_bound_start<N>(bindings: &[BoundSlot<N>], slot: Count) -> Result<EvalInt, EvalReject>
where
    N: Copy,
{
    if let Some(&bound) = bindings.get(slot.0)
        && bound.slot == slot
    {
        return Ok(EvalInt(i64::from(bound.start.0)));
    }
    for &bound in bindings {
        if bound.slot == slot {
            return Ok(EvalInt(i64::from(bound.start.0)));
        }
    }
    Err(EvalReject::Undefined)
}

/// Looks up one numeric fact `(slot, prop)` in one row's bounded fact list.
#[inline]
fn find_numeric_fact(
    facts: &[FactEntry],
    slot: Count,
    prop: SyntaxProperty,
) -> Result<EvalInt, EvalReject> {
    for fact in facts {
        if fact.slot == slot && fact.prop == prop {
            return match fact.val.as_ref() {
                SyntaxValue::Number(num) => Ok(EvalInt(i64::from(*num))),
                SyntaxValue::Absent
                | SyntaxValue::Text(_)
                | SyntaxValue::Expression(_)
                | SyntaxValue::FloatOrder { .. }
                | SyntaxValue::PatternStatus(_)
                | SyntaxValue::BindingState(_)
                | SyntaxValue::BindingAccess(_)
                | SyntaxValue::Items(_) => Err(EvalReject::Undefined),
            };
        }
    }
    Err(EvalReject::Undefined)
}

/// Flat reusable value stack for iterative post-order `Series` evaluation with zero per-step allocations.
struct SeriesEvalStack {
    /// Concatenated stack of `row_len`-sized value slices.
    buf: Vec<EvalInt>,
    /// Reusable ordered `(key, idx)` tree for `PriorMax` sweeps without per-step sorting.
    ordered: BTreeSet<(EvalInt, usize)>,
}

impl SeriesEvalStack {
    /// Append one leaf `Series::Start` or `Series::Column` slice directly onto `self.buf`.
    fn push_leaf<N>(&mut self, series: &Series, rows: &[FactRow<N>]) -> Result<(), EvalReject>
    where
        N: Copy,
    {
        match series {
            Series::Start(slot) => {
                for row in rows {
                    self.buf.push(find_bound_start(&row.bindings, *slot)?);
                }
                Ok(())
            }
            Series::Column(slot, prop) => {
                for row in rows {
                    self.buf.push(find_numeric_fact(&row.facts, *slot, *prop)?);
                }
                Ok(())
            }
            Series::Difference(..) | Series::PriorMax(..) | Series::Value(_) => {
                Err(EvalReject::Undefined)
            }
        }
    }

    /// Replace the top two `row_len` slices `(lhs, rhs)` with their checked element-wise difference.
    fn combine_diff(&mut self, row_len: usize) -> Result<(), EvalReject> {
        const SERIES_BUF_RETAIN_CAP: usize = 256;
        let two_slices = row_len.checked_mul(2).ok_or(EvalReject::Undefined)?;
        let lhs_start = self
            .buf
            .len()
            .checked_sub(two_slices)
            .ok_or(EvalReject::Undefined)?;
        let rhs_start = lhs_start + row_len;
        for offset in 0..row_len {
            let left_val = *self
                .buf
                .get(lhs_start + offset)
                .ok_or(EvalReject::Undefined)?;
            let right_val = *self
                .buf
                .get(rhs_start + offset)
                .ok_or(EvalReject::Undefined)?;
            let diff = left_val
                .0
                .checked_sub(right_val.0)
                .map(EvalInt)
                .ok_or(EvalReject::Undefined)?;
            if let Some(slot) = self.buf.get_mut(lhs_start + offset) {
                *slot = diff;
            }
        }
        self.buf.truncate(rhs_start);
        if self.buf.capacity() > SERIES_BUF_RETAIN_CAP {
            self.buf
                .shrink_to(SERIES_BUF_RETAIN_CAP.max(self.buf.len()));
        }
        Ok(())
    }

    /// Replace the top two `row_len` slices `(values, keys)` with running prior maximum ordered by `keys`.
    fn combine_prior_max(&mut self, row_len: usize) -> Result<(), EvalReject> {
        const SERIES_BUF_RETAIN_CAP: usize = 256;
        let two_slices = row_len.checked_mul(2).ok_or(EvalReject::Undefined)?;
        let val_start = self
            .buf
            .len()
            .checked_sub(two_slices)
            .ok_or(EvalReject::Undefined)?;
        let key_start = val_start + row_len;
        self.ordered = BTreeSet::new();
        if let Some(keys) = self.buf.get(key_start..key_start + row_len) {
            for (idx, &key) in keys.iter().enumerate() {
                self.ordered.extend([(key, idx)]);
            }
        }
        let mut best = PriorBest::Unset;
        if let Some(vals) = self.buf.get_mut(val_start..key_start) {
            for &(_, idx) in &self.ordered {
                if let Some(slot) = vals.get_mut(idx) {
                    let cur = *slot;
                    let prev = match best {
                        PriorBest::Unset => cur,
                        PriorBest::Max(max_val) => max_val,
                    };
                    *slot = prev;
                    best = PriorBest::Max(if cur.cmp(&prev) == Ordering::Greater {
                        cur
                    } else {
                        prev
                    });
                }
            }
        }
        self.buf.truncate(key_start);
        if self.buf.capacity() > SERIES_BUF_RETAIN_CAP {
            self.buf
                .shrink_to(SERIES_BUF_RETAIN_CAP.max(self.buf.len()));
        }
        Ok(())
    }
}

/// Evaluate one classic integer window `Series` across a group of rows (iterative post-order stack).
pub(super) fn eval_series<N>(
    series: &Series,
    rows: &[FactRow<N>],
) -> Result<Vec<EvalInt>, EvalReject>
where
    N: Copy,
{
    let row_len = rows.len();
    let mut work = vec![SeriesStep::Eval(series)];
    let mut stack = SeriesEvalStack {
        buf: Vec::with_capacity(row_len.saturating_mul(2)),
        ordered: BTreeSet::new(),
    };
    while let Some(step) = work.pop() {
        match step {
            SeriesStep::Eval(cur) => match cur {
                Series::Start(_) | Series::Column(..) => stack.push_leaf(cur, rows)?,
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
            SeriesStep::CombineDiff => stack.combine_diff(row_len)?,
            SeriesStep::CombinePriorMax => stack.combine_prior_max(row_len)?,
        }
    }
    if stack.buf.len() == row_len {
        Ok(stack.buf)
    } else {
        Err(EvalReject::Undefined)
    }
}

/// Evaluate one classic integer group-window expression across `rows` (iterative spine descent).
pub(super) fn eval_win<N>(expr: &MatchValue, rows: &[FactRow<N>]) -> Result<EvalInt, EvalReject>
where
    N: Copy,
{
    let mut cur = expr;
    while let MatchValue::Add(lhs, rhs) | MatchValue::Subtract(lhs, rhs) = cur {
        cur = if condition::has_window_expr(lhs) == Flag::Raised {
            lhs
        } else {
            rhs
        };
    }
    match cur {
        MatchValue::Maximum(series) => eval_series(series, rows)?
            .into_iter()
            .max()
            .ok_or(EvalReject::Undefined),
        MatchValue::DistinctCount(series) => {
            let count = eval_series(series, rows)?
                .into_iter()
                .collect::<BTreeSet<_>>()
                .len();
            let Ok(num) = i64::try_from(count) else {
                return Err(EvalReject::Undefined);
            };
            Ok(EvalInt(num))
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
        | MatchValue::CountInFile(_)
        | MatchValue::Add(..)
        | MatchValue::Subtract(..) => Err(EvalReject::Undefined),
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

/// Worklist item tracking whether a subexpression lies on the top-level `Add`/`Subtract` spine.
enum ClassicWinWalk<'a> {
    /// Directly reachable along top-level `Add`/`Subtract` nodes.
    OnSpine(&'a MatchValue),
    /// Inside a non-additive wrapper where any group-window node disqualifies the classic fast path.
    Disallowed(&'a MatchValue),
}

/// Return whether `expr` can be evaluated by the classic integer window fast path in one O(N) walk.
pub(super) fn is_classic_int_window(expr: &MatchValue) -> Flag {
    let mut stack = vec![ClassicWinWalk::OnSpine(expr)];
    let mut found: Option<&Series> = None;
    while let Some(item) = stack.pop() {
        match item {
            ClassicWinWalk::OnSpine(cur) => match cur {
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    if found.is_some() {
                        return Flag::Lowered;
                    }
                    found = Some(series);
                }
                MatchValue::Add(lhs, rhs) | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(ClassicWinWalk::OnSpine(rhs));
                    stack.push(ClassicWinWalk::OnSpine(lhs));
                }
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
                | MatchValue::CountInFile(inner) => stack.push(ClassicWinWalk::Disallowed(inner)),
                MatchValue::Tuple(items) => {
                    stack.extend(items.iter().map(ClassicWinWalk::Disallowed));
                }
                MatchValue::Concat(lhs, rhs) => {
                    stack.push(ClassicWinWalk::Disallowed(rhs));
                    stack.push(ClassicWinWalk::Disallowed(lhs));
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
            },
            ClassicWinWalk::Disallowed(cur) => match cur {
                MatchValue::Maximum(_) | MatchValue::DistinctCount(_) => return Flag::Lowered,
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
                | MatchValue::CountInFile(inner) => stack.push(ClassicWinWalk::Disallowed(inner)),
                MatchValue::Tuple(items) => {
                    stack.extend(items.iter().map(ClassicWinWalk::Disallowed));
                }
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(ClassicWinWalk::Disallowed(rhs));
                    stack.push(ClassicWinWalk::Disallowed(lhs));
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
            },
        }
    }
    match found {
        Some(series) if series_uses_value(series) == Flag::Lowered => Flag::Raised,
        _ => Flag::Lowered,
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
