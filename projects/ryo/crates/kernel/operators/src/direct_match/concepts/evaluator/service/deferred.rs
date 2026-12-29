//! Deferred file-stream and group-window drain helpers for `EvaluatorReader`.

use super::super::types::{
    DeferredOutput, EvalSpanKey, FactRow, FilePartition, Occurrence, RepeatedFacts, WinKey,
};
use super::row_eval::{BoundLookup, RowWorkBufs};
use super::window::GroupWinResult;
use super::{row_eval, window, window_eval, window_stream};
use crate::direct_match::schema::internal::PartitionKey;
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, DirectProgram, RowStrategy, SourceBytes,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_plan::pattern_plan::types::MatchExtent;
use ryo_table::table::types::Count;
use std::cmp::{Ordering, Reverse};
use std::collections::BTreeMap;
use std::mem;

/// Compare anchors in the same file order used by the general stream.
fn compare_occurrences<N>(left: &Occurrence<N>, right: &Occurrence<N>) -> Ordering {
    window::binding_order(&left.anchor)
        .cmp(&window::binding_order(&right.anchor))
        .then(left.seq.cmp(&right.seq))
}

/// Free the partition keys before delivering the repeats.
fn ordered_repeats<N>(state: RepeatedFacts<N>) -> Vec<Occurrence<N>> {
    let RepeatedFacts { first, mut kept } = state;
    drop(first);
    if !kept.is_sorted_by(|left, right| compare_occurrences(left, right) != Ordering::Greater) {
        kept.sort_unstable_by(compare_occurrences);
    }
    kept
}

/// One buffered group-window row tagged with its grouping key and insertion sequence.
struct GroupEntry<N> {
    /// Grouping key `(clause, anchor_id, anchor_span)`.
    key: WinKey,
    /// Monotonic insertion sequence preserving original order within a group.
    seq: usize,
    /// Surviving row payload.
    row: FactRow<N>,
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
        | MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Line
        | MatchExtent::Span(_)
        | MatchExtent::Bounds(..) => Count(0),
    };
    rows.filter_map(move |row| {
        let BoundLookup::Found(bound) = row_eval::find_bound(&row.bindings, slot) else {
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
        seq: base.0 + idx,
        row,
    })
}

/// Flat deferred file-stream and group-window queues accumulated during one file evaluation pass.
pub(super) struct DeferredQueue<N> {
    /// Ordered by clause at insertion, including across chunk boundaries.
    streams: BTreeMap<ClauseId, FilePartition<N>>,
    /// Flat buffer of group-window rows grouped by sorting on drain.
    group_entries: Vec<GroupEntry<N>>,
}

impl<N> DeferredQueue<N>
where
    N: Copy,
{
    /// Construct an empty flat deferred queue.
    pub(super) const fn new() -> Self {
        Self {
            streams: BTreeMap::new(),
            group_entries: Vec::new(),
        }
    }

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

    /// Route expanded rows for `clause` into stream buffers, window groups, or `on_emit`.
    pub(super) fn route_rows<F>(
        &mut self,
        clause: &CompiledClause,
        clause_id: ClauseId,
        rows: &mut Vec<FactRow<N>>,
        on_emit: F,
    ) -> Result<(), WalkError>
    where
        F: FnMut(FactRow<N>) -> Result<(), WalkError>,
    {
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
            return Ok(());
        }
        rows.drain(..).try_for_each(on_emit)
    }

    /// Drain deferred file-stream clauses and window groups through one shared emission callback.
    pub(super) fn drain_with<'a, T, F>(
        self,
        tree: &T,
        program: &'a DirectProgram,
        bufs: &mut RowWorkBufs<'a, N>,
        on_row: F,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
        F: FnMut(&CompiledClause, ClauseId, DeferredOutput<N>, &[Count]) -> Result<(), WalkError>,
    {
        let mut drainer = DeferredDrainer {
            tree,
            program,
            group_entries: self.group_entries,
            bufs,
            on_row,
        };
        drainer.drain_stream_clauses(self.streams)?;
        drainer.drain_window_groups()
    }
}

/// Stateful drainer executing buffered stream clauses followed by buffered window groups.
struct DeferredDrainer<'a, 'b, 't, T: SyntaxTreeServicePort, F> {
    /// Live syntax tree.
    tree: &'t T,
    /// Compiled direct-match program.
    program: &'a DirectProgram,
    /// Flat buffer of group-windowed rows awaiting evaluation.
    group_entries: Vec<GroupEntry<T::Node>>,
    /// Shared per-file row evaluation buffers and lazy line index.
    bufs: &'b mut RowWorkBufs<'a, T::Node>,
    /// Emission callback invoked for each surviving deferred row.
    on_row: F,
}

/// Sort buffered group-windowed entries descending by `key`, breaking ties ascending by `seq`.
///
/// Parameterized only by `N` (not `T` or closure `F`) to avoid duplicate `core::slice::sort` codegen.
fn sort_group_entries<N>(entries: &mut [GroupEntry<N>]) {
    entries.sort_unstable_by_key(|entry| (Reverse(entry.key), entry.seq));
}

impl<'a, T, F> DeferredDrainer<'a, '_, '_, T, F>
where
    T: SyntaxTreeServicePort,
    F: FnMut(&CompiledClause, ClauseId, DeferredOutput<T::Node>, &[Count]) -> Result<(), WalkError>,
{
    /// Route surviving stream rows into `self.group_entries` (if windowed) or directly to `self.on_row`.
    fn dispatch_stream_kept(
        &mut self,
        clause: &CompiledClause,
        cid: ClauseId,
        kept: Vec<FactRow<T::Node>>,
    ) -> Result<(), WalkError> {
        if window::clause_has_group_win(clause) == Flag::Raised {
            self.group_entries.extend(group_rows(
                kept.into_iter(),
                clause.extent,
                cid,
                Count(self.group_entries.len()),
            ));
            return Ok(());
        }
        self.bufs.populate_lines_for_extent(clause.extent);
        for row in kept {
            (self.on_row)(
                clause,
                cid,
                DeferredOutput::Row(row),
                &self.bufs.line_starts,
            )?;
        }
        Ok(())
    }

    /// Drain all file partitions by ascending clause before group windows.
    fn drain_stream_clauses(
        &mut self,
        streams: BTreeMap<ClauseId, FilePartition<T::Node>>,
    ) -> Result<(), WalkError> {
        // Each disjoint partition is consumed once, already in clause order.
        streams.into_iter().try_for_each(|(cid, partition)| {
            let clause = self
                .program
                .body
                .clauses
                .get(cid.0)
                .ok_or(WalkError::Library)?;
            let stream_rows = match partition {
                FilePartition::Ordered(rows) => rows,
                FilePartition::Repeated(state) => {
                    return ordered_repeats(state).into_iter().try_for_each(|item| {
                        (self.on_row)(
                            clause,
                            cid,
                            DeferredOutput::Anchor(item.anchor),
                            &self.bufs.line_starts,
                        )
                    });
                }
            };
            let kept = window_stream::filter_file_stream_rows(
                self.tree,
                clause,
                stream_rows,
                self.bufs.file,
                self.bufs.source,
                &mut self.bufs.line_starts,
                &mut self.bufs.eval,
            )?;
            self.dispatch_stream_kept(clause, cid, kept)
        })
    }

    /// Filter one window group's rows against `wins` and deliver survivors to `self.on_row`.
    fn emit_window_group_rows(
        &mut self,
        clause: &'a CompiledClause,
        clause_id: ClauseId,
        group: Vec<FactRow<T::Node>>,
        wins: &[GroupWinResult<'a>],
    ) -> Result<(), WalkError> {
        self.bufs.ensure_lines_for_wins(wins);
        self.bufs.populate_lines_for_extent(clause.extent);
        for row in group {
            if self
                .bufs
                .eval_window_row(self.tree, wins, &clause.anc_count_queries, &row)?
                == Flag::Raised
            {
                (self.on_row)(
                    clause,
                    clause_id,
                    DeferredOutput::Row(row),
                    &self.bufs.line_starts,
                )?;
            }
        }
        Ok(())
    }

    /// Evaluate all buffered group-windowed rows in ascending `WinKey` order using O(1) tail drains.
    fn drain_window_groups(mut self) -> Result<(), WalkError> {
        if self.group_entries.is_empty() {
            return Ok(());
        }
        let mut group_entries = mem::take(&mut self.group_entries);
        sort_group_entries(&mut group_entries);
        while let Some(last) = group_entries.last() {
            let group_key = last.key;
            let run_start = group_entries.partition_point(|entry| entry.key > group_key);
            let group: Vec<FactRow<T::Node>> = group_entries
                .drain(run_start..)
                .map(|entry| entry.row)
                .collect();
            let clause = self
                .program
                .body
                .clauses
                .get(group_key.clause.0)
                .ok_or(WalkError::Library)?;
            let wins = window_eval::compute_group_wins(
                self.tree,
                clause,
                &group,
                self.bufs.file,
                self.bufs.source,
                &mut self.bufs.line_starts,
                &mut self.bufs.eval,
            );
            self.emit_window_group_rows(clause, group_key.clause, group, &wins)?;
        }
        Ok(())
    }
}
