//! Deferred file-stream and group-window drain helpers for `EvaluatorReader`.

use super::super::types::{EvalSpanKey, FactRow, WinKey};
use super::row_eval::{BoundLookup, RowWorkBufs};
use super::window::GroupWinResult;
use super::{row_eval, window, window_eval, window_stream};
use crate::direct_match::schema::{ClauseId, CompiledClause, DirectProgram};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_plan::pattern_plan::types::MatchExtent;
use ryo_table::table::types::Count;
use std::cmp::Reverse;

/// Return the capture slot used as the window grouping key for `extent`.
#[inline]
const fn extent_group_slot(extent: MatchExtent) -> Count {
    match extent {
        MatchExtent::Keyed(slot) | MatchExtent::Exclude(slot) => slot,
        MatchExtent::ExcludeSpan(_)
        | MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Line
        | MatchExtent::Span(_)
        | MatchExtent::Bounds(..) => Count(0),
    }
}

/// One buffered file-stream row tagged with its owning clause and insertion sequence.
struct StreamEntry<N> {
    /// Owning clause ordinal.
    clause: ClauseId,
    /// Monotonic insertion sequence preserving original order within a clause.
    seq: usize,
    /// Surviving row payload.
    row: FactRow<N>,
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

/// Flat deferred file-stream and group-window queues accumulated during one file evaluation pass.
pub(super) struct DeferredQueue<N> {
    /// Flat buffer of file-stream rows grouped by sorting on drain.
    stream_entries: Vec<StreamEntry<N>>,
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
            stream_entries: Vec::new(),
            group_entries: Vec::new(),
        }
    }

    /// Insert `row` into `self.group_entries` keyed by `clause.extent` when the key slot is bound.
    fn push_window_group(&mut self, clause: &CompiledClause, clause_id: ClauseId, row: FactRow<N>) {
        let key_slot = extent_group_slot(clause.extent);
        if let BoundLookup::Found(bound) = row_eval::find_bound(&row.bindings, key_slot) {
            let seq = self.group_entries.len();
            self.group_entries.push(GroupEntry {
                key: WinKey {
                    clause: clause_id,
                    id: bound.id,
                    span: EvalSpanKey {
                        start: bound.start,
                        end: bound.end,
                    },
                },
                seq,
                row,
            });
        }
    }

    /// Route expanded rows for `clause` into stream buffers, window groups, or `on_emit`.
    pub(super) fn route_rows<F>(
        &mut self,
        clause: &CompiledClause,
        clause_id: ClauseId,
        rows: &mut Vec<FactRow<N>>,
        mut on_emit: F,
    ) -> Result<(), WalkError>
    where
        F: FnMut(FactRow<N>) -> Result<(), WalkError>,
    {
        let is_stream = window::clause_has_file_stream(clause) == Flag::Raised;
        for row in rows.drain(..) {
            if is_stream {
                let seq = self.stream_entries.len();
                self.stream_entries.push(StreamEntry {
                    clause: clause_id,
                    seq,
                    row,
                });
            } else if clause.has_window == Flag::Raised {
                self.push_window_group(clause, clause_id, row);
            } else {
                on_emit(row)?;
            }
        }
        Ok(())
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
        F: FnMut(&CompiledClause, ClauseId, FactRow<N>, &[Count]) -> Result<(), WalkError>,
    {
        let mut drainer = DeferredDrainer {
            tree,
            program,
            group_entries: self.group_entries,
            bufs,
            on_row,
        };
        drainer.drain_stream_clauses(self.stream_entries)?;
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

/// Sort buffered file-stream entries descending by `clause`, breaking ties ascending by `seq`.
///
/// Parameterized only by `N` (not `T` or closure `F`) to avoid duplicate `core::slice::sort` codegen.
fn sort_stream_entries<N>(entries: &mut [StreamEntry<N>]) {
    entries.sort_unstable_by_key(|entry| (Reverse(entry.clause), entry.seq));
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
    F: FnMut(&CompiledClause, ClauseId, FactRow<T::Node>, &[Count]) -> Result<(), WalkError>,
{
    /// Route surviving stream rows into `self.group_entries` (if windowed) or directly to `self.on_row`.
    fn dispatch_stream_kept(
        &mut self,
        clause: &CompiledClause,
        cid: ClauseId,
        kept: Vec<FactRow<T::Node>>,
    ) -> Result<(), WalkError> {
        let has_group = window::clause_has_group_win(clause) == Flag::Raised;
        if !has_group {
            self.bufs.populate_lines_for_extent(clause.extent);
        }
        let key_slot = extent_group_slot(clause.extent);
        for row in kept {
            if has_group {
                if let BoundLookup::Found(bound) = row_eval::find_bound(&row.bindings, key_slot) {
                    let seq = self.group_entries.len();
                    self.group_entries.push(GroupEntry {
                        key: WinKey {
                            clause: cid,
                            id: bound.id,
                            span: EvalSpanKey {
                                start: bound.start,
                                end: bound.end,
                            },
                        },
                        seq,
                        row,
                    });
                }
            } else {
                (self.on_row)(clause, cid, row, &self.bufs.line_starts)?;
            }
        }
        Ok(())
    }

    /// Evaluate all buffered file-stream clauses in ascending `ClauseId` order using O(1) tail drains.
    fn drain_stream_clauses(
        &mut self,
        mut stream_entries: Vec<StreamEntry<T::Node>>,
    ) -> Result<(), WalkError> {
        if stream_entries.is_empty() {
            return Ok(());
        }
        sort_stream_entries(&mut stream_entries);
        while let Some(last) = stream_entries.last() {
            let cid = last.clause;
            let run_start = stream_entries.partition_point(|entry| entry.clause > cid);
            let stream_rows: Vec<FactRow<T::Node>> = stream_entries
                .drain(run_start..)
                .map(|entry| entry.row)
                .collect();
            let clause = self
                .program
                .body
                .clauses
                .get(cid.0)
                .ok_or(WalkError::Library)?;
            let kept = window_stream::filter_file_stream_rows(
                self.tree,
                clause,
                stream_rows,
                self.bufs.file,
                self.bufs.source,
                &mut self.bufs.line_starts,
                &mut self.bufs.eval,
            )?;
            self.dispatch_stream_kept(clause, cid, kept)?;
        }
        Ok(())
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
                (self.on_row)(clause, clause_id, row, &self.bufs.line_starts)?;
            }
        }
        Ok(())
    }

    /// Evaluate all buffered group-windowed rows in ascending `WinKey` order using O(1) tail drains.
    fn drain_window_groups(mut self) -> Result<(), WalkError> {
        if self.group_entries.is_empty() {
            return Ok(());
        }
        let mut group_entries = std::mem::take(&mut self.group_entries);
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
