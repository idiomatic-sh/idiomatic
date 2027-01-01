//! Pure window-aggregate, file-preorder stream, and row-classification helpers for `evaluator`.

use super::super::schema::{
    BindingsView, BoundLookup, CfgRank, CfgRankedHeader, ClassicWinWalk, ClassicWindowSeries,
    EvalInt, EvalReject, PreorderKey, PriorBest, SeriesOrderKey, SeriesStep,
};
use super::super::types::{FactRow, FactView, SeriesEvalStack};
use super::{condition, policy};
use crate::direct_match::concepts::matched_hits::schema::HitHeader;
use crate::direct_match::schema::{BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup};
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Count, Flag, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::cmp::Ordering;
use std::collections::BTreeSet;

/// High-water retain capacity for reusable series evaluation buffers.
const SERIES_BUF_RETAIN_CAP: usize = 256;

/// Return whether `expr` contains any group-window aggregate (`Maximum` or `DistinctCount`).
pub(super) fn has_group_window_expr(expr: &MatchValue) -> Flag {
    if matches!(expr, MatchValue::Maximum(_) | MatchValue::DistinctCount(_)) {
        return Flag::Raised;
    }
    if matches!(
        expr,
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
    ) {
        return Flag::Lowered;
    }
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

/// Return whether either side of `cond` uses a file-stream operator.
#[inline]
pub(super) const fn cond_has_file_stream(cond: &CompiledCondition) -> Flag {
    cond.meta.has_file_stream
}

/// Return whether either side of `cond` uses a group-window operator.
#[inline]
pub(super) const fn cond_has_group_win(cond: &CompiledCondition) -> Flag {
    cond.meta.has_group_win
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

/// Partition hit headers stably so clauses requiring CFG flow queries execute before non-CFG clauses.
pub(super) fn sort_cfg_hits_first(clauses: &[CompiledClause], headers: &mut [HitHeader]) {
    let cfg_count = headers
        .iter()
        .filter(|hit| {
            clauses
                .get(hit.clause.0)
                .is_some_and(|clause| clause.needs_cfg == Flag::Raised)
        })
        .count();
    if cfg_count == 0 || cfg_count == headers.len() {
        return;
    }
    let mut indexed: Vec<CfgRankedHeader> = headers
        .iter()
        .enumerate()
        .map(|(idx, &header)| {
            let is_cfg = clauses
                .get(header.clause.0)
                .is_some_and(|clause| clause.needs_cfg == Flag::Raised);
            CfgRankedHeader {
                rank: CfgRank(u8::from(!is_cfg)),
                idx: Count(idx),
                header,
            }
        })
        .collect();
    indexed.sort_unstable_by_key(|entry| (entry.rank, entry.idx));
    for (dst, entry) in headers.iter_mut().zip(indexed) {
        *dst = entry.header;
    }
}

/// Looks up the start byte offset of capture `slot` in one row's binding list (O(1) when dense).
#[inline]
fn find_bound_start<N>(bindings: BindingsView<'_, N>, slot: Count) -> Result<EvalInt, EvalReject>
where
    N: Copy,
{
    match policy::find_bound_slot(bindings, slot) {
        BoundLookup::Found(bound) => Ok(EvalInt(i64::from(bound.start.0))),
        BoundLookup::Absent => Err(EvalReject::Undefined),
    }
}

/// Looks up one numeric fact `(slot, prop)` in one row's bounded fact list.
#[inline]
fn find_numeric_fact(
    facts: FactView<'_>,
    slot: Count,
    prop: SyntaxProperty,
) -> Result<EvalInt, EvalReject> {
    let mut matched = None;
    match facts {
        FactView::Direct(direct) => {
            for fact in direct {
                if fact.direct_slot == slot && fact.direct_prop == prop {
                    matched = Some(&fact.direct_val);
                    break;
                }
            }
        }
        FactView::Shared(shared) => {
            for fact in shared {
                if fact.slot == slot && fact.prop == prop {
                    matched = Some(fact.val.as_ref());
                    break;
                }
            }
        }
        FactView::Appended { prefix, tail } => {
            for fact in prefix {
                if fact.slot == slot && fact.prop == prop {
                    matched = Some(fact.val.as_ref());
                    break;
                }
            }
            if matched.is_none() && tail.slot == slot && tail.prop == prop {
                matched = Some(tail.val.as_ref());
            }
        }
    }
    match matched {
        Some(SyntaxValue::Number(num)) => Ok(EvalInt(i64::from(*num))),
        _ => Err(EvalReject::Undefined),
    }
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
                    self.buf.push(find_bound_start(row.bindings.view(), *slot)?);
                }
                Ok(())
            }
            Series::Column(slot, prop) => {
                for row in rows {
                    self.buf
                        .push(find_numeric_fact(row.facts.view(), *slot, *prop)?);
                }
                Ok(())
            }
            Series::Difference(..) | Series::PriorMax(..) | Series::Value(_) => {
                Err(EvalReject::Undefined)
            }
        }
    }

    /// Replace the top two `row_len` slices `(lhs, rhs)` with their checked element-wise difference.
    fn combine_diff(&mut self, row_len: Count) -> Result<(), EvalReject> {
        let two_slices = row_len.0.checked_mul(2).ok_or(EvalReject::Undefined)?;
        let lhs_start = self
            .buf
            .len()
            .checked_sub(two_slices)
            .ok_or(EvalReject::Undefined)?;
        let rhs_start = lhs_start + row_len.0;
        for offset in 0..row_len.0 {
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
    fn combine_prior_max(
        &mut self,
        row_len: Count,
        ordered: &mut BTreeSet<SeriesOrderKey>,
    ) -> Result<(), EvalReject> {
        let two_slices = row_len.0.checked_mul(2).ok_or(EvalReject::Undefined)?;
        let val_start = self
            .buf
            .len()
            .checked_sub(two_slices)
            .ok_or(EvalReject::Undefined)?;
        let key_start = val_start + row_len.0;
        ordered.clear();
        if let Some(keys) = self.buf.get(key_start..key_start + row_len.0) {
            for (idx, &value) in keys.iter().enumerate() {
                ordered.extend([SeriesOrderKey {
                    value,
                    row_idx: Count(idx),
                }]);
            }
        }
        let mut best = PriorBest::Unset;
        if let Some(vals) = self.buf.get_mut(val_start..key_start) {
            for entry in ordered.iter() {
                if let Some(slot) = vals.get_mut(entry.row_idx.0) {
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
    let row_len = Count(rows.len());
    let mut work = vec![SeriesStep::Eval(series)];
    let mut stack = SeriesEvalStack {
        buf: Vec::with_capacity(row_len.0.saturating_mul(2)),
    };
    let mut ordered = BTreeSet::new();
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
            SeriesStep::CombinePriorMax => stack.combine_prior_max(row_len, &mut ordered)?,
        }
    }
    if stack.buf.len() == row_len.0 {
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

/// Return whether `expr` can be evaluated by the classic integer window fast path in one O(N) walk.
pub(super) fn is_classic_int_window(expr: &MatchValue) -> Flag {
    let mut stack = vec![ClassicWinWalk::OnSpine(expr)];
    let mut found = ClassicWindowSeries::Absent;
    while let Some(item) = stack.pop() {
        match item {
            ClassicWinWalk::OnSpine(cur) => match cur {
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    if matches!(found, ClassicWindowSeries::Found(_)) {
                        return Flag::Lowered;
                    }
                    found = ClassicWindowSeries::Found(series);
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
        ClassicWindowSeries::Found(series) if series_uses_value(series) == Flag::Lowered => {
            Flag::Raised
        }
        ClassicWindowSeries::Absent | ClassicWindowSeries::Found(_) => Flag::Lowered,
    }
}

/// File preorder uses widest-first among identical starts.
pub(super) const fn binding_order<N>(slot: &BoundSlot<N>) -> PreorderKey {
    PreorderKey {
        start: slot.start,
        inv_end: Offset(u32::MAX - slot.end.0),
    }
}

/// Compute the preorder sort key for `row` based on capture slot 0.
pub(super) fn row_preorder_key<N>(row: &FactRow<N>) -> PreorderKey
where
    N: Copy,
{
    match policy::find_bound_slot(row.bindings.view(), Count(0)) {
        BoundLookup::Found(slot0) => binding_order(&slot0),
        BoundLookup::Absent => PreorderKey {
            start: Offset(u32::MAX),
            inv_end: Offset(u32::MAX),
        },
    }
}
