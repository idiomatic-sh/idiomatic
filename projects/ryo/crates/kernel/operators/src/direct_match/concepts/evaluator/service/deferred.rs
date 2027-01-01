//! Deferred file-stream and group-window drain helpers for `EvaluatorStreamService`.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{BoundLookup, EvalSpanKey, GroupSeq, WinKey};
use super::super::types::{
    DeferredOutput, DeferredQueue, FactRow, FilePartition, GroupEntry, Occurrence,
    ReadyDeferredRow, RepeatedEntry, RepeatedFacts,
};
use super::{EvaluatorStreamService, policy, window};
use crate::direct_match::concepts::program_ir::schema::{PartitionKey, RowStrategy};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::{BoundSlot, CompiledClause};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_plan::pattern_plan::types::MatchExtent;
use ryo_relations::table::types::Count;
use std::cmp::{Ordering, Reverse};
use std::mem;

/// Compare anchors in the same file order used by the general stream.
fn compare_occurrences<N>(left: &Occurrence<N>, right: &Occurrence<N>) -> Ordering {
    window::binding_order(&left.anchor)
        .cmp(&window::binding_order(&right.anchor))
        .then(left.seq.cmp(&right.seq))
}

/// Grouping after a file window and direct grouping use the same key.
fn group_rows<N>(
    rows: impl Iterator<Item = FactRow<N>>,
    extent: MatchExtent,
    clause: ClauseId,
    base: Count,
) -> impl Iterator<Item = GroupEntry<N>>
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
        let BoundLookup::Found(bound) = policy::find_bound_slot(row.bindings.view(), slot) else {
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
        seq: GroupSeq(base.0 + idx),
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
        let seq = Count(state.first.len() + state.kept.len());
        let mut current = Occurrence { anchor: first, seq };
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
    /// rows ready for immediate emission remain in `rows`.
    pub(super) fn route_rows(
        &mut self,
        clause: &CompiledClause,
        clause_id: ClauseId,
        rows: &mut Vec<FactRow<N>>,
    ) -> Result<(), WalkError> {
        if rows.is_empty() {
            return Ok(());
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
            return Ok(());
        }
        if clause.rows == RowStrategy::Group {
            self.group_entries.extend(group_rows(
                rows.drain(..),
                clause.extent,
                clause_id,
                Count(self.group_entries.len()),
            ));
        }
        Ok(())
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
        group: Vec<FactRow<T::Node>>,
        ready: &mut Vec<ReadyDeferredRow<T::Node>>,
    ) -> Result<(), WalkError> {
        let clause = self
            .program
            .body
            .clauses
            .get(clause_id.0)
            .ok_or(WalkError::Library)?;
        let wins = self.compute_group_wins(clause, &group);
        self.bufs.ensure_lines_for_wins(&wins);
        self.bufs.populate_lines_for_extent(clause.extent);
        for row in group {
            if self.eval_window_row(&wins, &clause.anc_count_queries, &row)? == Flag::Raised {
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
                    if window::clause_has_group_win(clause) == Flag::Raised {
                        group_entries.extend(group_rows(
                            kept.into_iter(),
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
        while let Some(last) = group_entries.last() {
            let group_key = last.key;
            let run_start = group_entries.partition_point(|entry| entry.key > group_key);
            let group: Vec<FactRow<T::Node>> = group_entries
                .drain(run_start..)
                .map(|entry| entry.row)
                .collect();
            self.collect_window_group_rows(group_key.clause, group, &mut ready)?;
        }
        Ok(ready)
    }
}
