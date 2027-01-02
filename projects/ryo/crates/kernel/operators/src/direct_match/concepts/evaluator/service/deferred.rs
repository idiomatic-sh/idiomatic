//! Deferred file-stream/group-window drain helpers and integer window `Series` evaluation.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{
    BoundLookup, EvalInt, EvalReject, EvalSpanKey, PriorBest, SeriesOrderKey, SeriesStep, WinKey,
};
use super::super::types::{
    DeferredOutput, DeferredQueue, FactPoolEntry, FactRow, FactView, FilePartition, GroupEntry,
    Occurrence, ReadyDeferredRow, RepeatedEntry, RepeatedFacts, SeriesEvalStack,
};
use super::{EvaluatorStreamService, policy};
use crate::direct_match::concepts::program_ir::schema::{PartitionKey, RowStrategy};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::{BoundSlot, CompiledClause};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_plan::pattern_plan::types::{MatchExtent, Series};
use ryo_relations::table::types::Count;
use std::cmp::{Ordering, Reverse};
use std::collections::BTreeSet;
use std::mem;

/// High-water retain capacity for reusable series evaluation buffers.
const SERIES_BUF_RETAIN_CAP: usize = 256;

impl SeriesEvalStack {
    /// Append one leaf `Series::Start` or `Series::Column` slice directly onto `self.buf`.
    fn push_leaf<N>(
        &mut self,
        series: &Series,
        rows: &[FactRow<N>],
        binding_pool: &[BoundSlot<N>],
        fact_pool: &[FactPoolEntry],
    ) -> Result<(), EvalReject>
    where
        N: Copy,
    {
        match series {
            Series::Start(slot) => {
                for row in rows {
                    let BoundLookup::Found(bound) =
                        policy::find_bound_slot(row.bindings.view(binding_pool), *slot)
                    else {
                        return Err(EvalReject::Undefined);
                    };
                    self.buf.push(EvalInt(i64::from(bound.start.0)));
                }
                Ok(())
            }
            Series::Column(slot, prop) => {
                for row in rows {
                    let facts = FactView::Pool {
                        pool: fact_pool,
                        head: row.facts,
                    };
                    match facts.lookup(*slot, *prop)? {
                        SyntaxValue::Number(num) => self.buf.push(EvalInt(i64::from(*num))),
                        SyntaxValue::Absent
                        | SyntaxValue::Text(_)
                        | SyntaxValue::PatternStatus(_)
                        | SyntaxValue::BindingState(_)
                        | SyntaxValue::BindingAccess(_)
                        | SyntaxValue::Expression(_)
                        | SyntaxValue::FloatOrder { .. }
                        | SyntaxValue::Items(_) => return Err(EvalReject::Undefined),
                    }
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
        let two = row_len.0.checked_mul(2).ok_or(EvalReject::Undefined)?;
        let lhs_start = self
            .buf
            .len()
            .checked_sub(two)
            .ok_or(EvalReject::Undefined)?;
        let rhs_start = lhs_start + row_len.0;
        for off in 0..row_len.0 {
            let left = *self.buf.get(lhs_start + off).ok_or(EvalReject::Undefined)?;
            let right = *self.buf.get(rhs_start + off).ok_or(EvalReject::Undefined)?;
            let diff = left
                .0
                .checked_sub(right.0)
                .map(EvalInt)
                .ok_or(EvalReject::Undefined)?;
            if let Some(slot) = self.buf.get_mut(lhs_start + off) {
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
        let two = row_len.0.checked_mul(2).ok_or(EvalReject::Undefined)?;
        let val_start = self
            .buf
            .len()
            .checked_sub(two)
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

/// Evaluate one integer window `Series` across a group of rows (iterative post-order stack).
pub(super) fn eval_series<N>(
    series: &Series,
    rows: &[FactRow<N>],
    binding_pool: &[BoundSlot<N>],
    fact_pool: &[FactPoolEntry],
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
                Series::Start(_) | Series::Column(..) => {
                    stack.push_leaf(cur, rows, binding_pool, fact_pool)?;
                }
                Series::Difference(lhs, rhs) => {
                    work.extend([
                        SeriesStep::CombineDiff,
                        SeriesStep::Eval(rhs),
                        SeriesStep::Eval(lhs),
                    ]);
                }
                Series::PriorMax(values, keys) => {
                    work.extend([
                        SeriesStep::CombinePriorMax,
                        SeriesStep::Eval(keys),
                        SeriesStep::Eval(values),
                    ]);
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

/// Compare anchors in the same file order used by the general stream.
fn compare_occurrences<N>(left: &Occurrence<N>, right: &Occurrence<N>) -> Ordering {
    policy::binding_order(&left.anchor)
        .cmp(&policy::binding_order(&right.anchor))
        .then(left.seq.cmp(&right.seq))
}

/// Grouping after a file window and direct grouping use the same key.
fn group_rows<'p, N>(
    rows: impl Iterator<Item = FactRow<N>> + 'p,
    binding_pool: &'p [BoundSlot<N>],
    extent: MatchExtent,
    clause: ClauseId,
    base: Count,
) -> impl Iterator<Item = GroupEntry<N>> + 'p
where
    N: Copy,
{
    let slot = match extent {
        MatchExtent::Keyed(slot) | MatchExtent::Exclude(slot) => slot,
        MatchExtent::ExcludeSpan(_)
        | MatchExtent::ExcludeLine
        | MatchExtent::ExcludeBounds(..)
        | MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Line
        | MatchExtent::Span(_)
        | MatchExtent::Bounds(..) => Count(0),
    };
    rows.filter_map(move |row| {
        let BoundLookup::Found(bound) =
            policy::find_bound_slot(row.bindings.view(binding_pool), slot)
        else {
            return None;
        };
        Some((row, bound))
    })
    .enumerate()
    .map(move |(idx, (row, bound))| GroupEntry {
        key: WinKey {
            clause,
            id: bound.id,
            span: EvalSpanKey {
                start: bound.start,
                end: bound.end,
            },
        },
        seq: Count(base.0 + idx),
        row,
    })
}

impl<N> DeferredQueue<N>
where
    N: Copy,
{
    /// Bind the key to the earliest anchor for this clause.
    pub(super) fn repeat(
        &mut self,
        clause: ClauseId,
        bytes: SourceBytes<'_>,
        first: BoundSlot<N>,
    ) -> Result<(), WalkError> {
        let FilePartition::Repeated(state) = self.streams.entry(clause).or_insert_with(|| {
            FilePartition::Repeated(RepeatedFacts {
                first: FxHashMap::with_hasher(FxBuildHasher),
                kept: Vec::new(),
            })
        }) else {
            return Err(WalkError::Library);
        };
        let mut current = Occurrence {
            anchor: first,
            seq: Count(state.first.len() + state.kept.len()),
        };
        if let Some(earliest) = state.first.get_mut(bytes.0) {
            if compare_occurrences(&current, earliest) == Ordering::Less {
                mem::swap(&mut current, earliest);
            }
            state.kept.push(current);
        } else {
            state
                .first
                .extend([(PartitionKey(Box::from(bytes.0)), current)]);
        }
        Ok(())
    }

    /// Route expanded rows for `clause` into deferred stream buffers or window groups;
    /// returns `Flag::Raised` iff at least one row escaped into `self`, leaving immediate rows in `rows`.
    pub(super) fn route_rows(
        &mut self,
        clause: &CompiledClause,
        clause_id: ClauseId,
        binding_pool: &[BoundSlot<N>],
        rows: &mut Vec<FactRow<N>>,
    ) -> Result<Flag, WalkError> {
        if rows.is_empty() {
            return Ok(Flag::Lowered);
        }
        if matches!(clause.rows, RowStrategy::File | RowStrategy::Repeated(_)) {
            let FilePartition::Ordered(dst) = self
                .streams
                .entry(clause_id)
                .or_insert_with(|| FilePartition::Ordered(Vec::new()))
            else {
                return Err(WalkError::Library);
            };
            dst.append(rows);
            return Ok(Flag::Raised);
        }
        if clause.rows == RowStrategy::Group {
            let before = self.group_entries.len();
            self.group_entries.extend(group_rows(
                rows.drain(..),
                binding_pool,
                clause.extent,
                clause_id,
                Count(before),
            ));
            return Ok(if self.group_entries.len() > before {
                Flag::Raised
            } else {
                Flag::Lowered
            });
        }
        Ok(Flag::Lowered)
    }
}

impl<Owner, T, H> EvaluatorStreamService<'_, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Evaluate window aggregates for one grouped row run and append surviving rows into `ready`.
    fn collect_window_group_rows(
        &mut self,
        clause_id: ClauseId,
        group: &[FactRow<T::Node>],
        ready: &mut Vec<ReadyDeferredRow<T::Node>>,
    ) -> Result<(), WalkError> {
        let clause = self
            .program
            .body
            .clauses
            .get(clause_id.0)
            .ok_or(WalkError::Library)?;
        let plan = self.compute_group_wins(clause, group);
        self.bufs.populate_lines_for_extent(clause.extent);
        for &row in group {
            if self.eval_window_row(&plan, &clause.anc_count_queries, row)? == Flag::Raised {
                ready.push(ReadyDeferredRow {
                    clause: clause_id,
                    output: DeferredOutput::Row(row),
                });
            }
        }
        Ok(())
    }

    /// Evaluate all deferred file-stream clauses and window groups, returning surviving rows in canonical order.
    pub(super) fn evaluate_deferred(
        &mut self,
        queue: DeferredQueue<T::Node>,
    ) -> Result<Vec<ReadyDeferredRow<T::Node>>, WalkError> {
        let DeferredQueue {
            streams,
            mut group_entries,
        } = queue;
        let mut ready: Vec<ReadyDeferredRow<T::Node>> = Vec::new();
        let mut repeats: Vec<RepeatedEntry<T::Node>> = Vec::new();
        for (cid, partition) in streams {
            let clause = self
                .program
                .body
                .clauses
                .get(cid.0)
                .ok_or(WalkError::Library)?;
            match partition {
                FilePartition::Repeated(RepeatedFacts { first, kept }) => {
                    drop(first);
                    repeats.extend(kept.into_iter().map(|occurrence| RepeatedEntry {
                        clause: cid,
                        occurrence,
                    }));
                }
                FilePartition::Ordered(rows) => {
                    let kept = self.filter_file_stream_rows(clause, rows)?;
                    if policy::clause_has_group_win(clause) == Flag::Raised {
                        group_entries.extend(group_rows(
                            kept.into_iter(),
                            &self.bufs.binding_pool,
                            clause.extent,
                            cid,
                            Count(group_entries.len()),
                        ));
                    } else {
                        ready.extend(kept.into_iter().map(|row| ReadyDeferredRow {
                            clause: cid,
                            output: DeferredOutput::Row(row),
                        }));
                    }
                }
            }
        }
        if !repeats.is_empty() {
            let cmp = |left: &RepeatedEntry<T::Node>, right: &RepeatedEntry<T::Node>| {
                left.clause
                    .cmp(&right.clause)
                    .then_with(|| compare_occurrences(&left.occurrence, &right.occurrence))
            };
            if !repeats.is_sorted_by(|left, right| cmp(left, right) != Ordering::Greater) {
                repeats.sort_unstable_by(cmp);
            }
            ready.extend(repeats.into_iter().map(|entry| ReadyDeferredRow {
                clause: entry.clause,
                output: DeferredOutput::Anchor(entry.occurrence.anchor),
            }));
        }
        if group_entries.is_empty() {
            return Ok(ready);
        }
        group_entries.sort_unstable_by_key(|entry| (Reverse(entry.key), entry.seq));
        let mut group = Vec::new();
        while let Some(last) = group_entries.last() {
            let group_key = last.key;
            let run_start = group_entries.partition_point(|entry| entry.key > group_key);
            group.clear();
            group.extend(group_entries.drain(run_start..).map(|entry| entry.row));
            self.collect_window_group_rows(group_key.clause, &group, &mut ready)?;
        }
        Ok(ready)
    }
}
