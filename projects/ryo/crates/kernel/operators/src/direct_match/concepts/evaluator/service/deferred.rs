//! Deferred file-stream and group-window drain helpers for `EvaluatorReader`.

use super::super::types::{EvalSpanKey, FactRow, WinKey};
use super::window::GroupWinResult;
use super::{extent, row_eval, window, window_eval, window_stream};
use crate::direct_match::schema::{
    ClauseId, CompiledClause, DirectProgram, FileContext, SourceBytes,
};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_plan::pattern_plan::types::MatchExtent;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Borrowed file metadata and source bytes threaded through window/stream drain helpers.
#[derive(Clone, Copy)]
pub(super) struct DrainSource<'a> {
    /// File path and host attributes.
    pub(super) file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub(super) source: SourceBytes<'a>,
}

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

/// Insert `row` into its window group keyed by `clause.extent` when the key slot is bound.
pub(super) fn push_window_group<N>(
    clause: &CompiledClause,
    clause_id: ClauseId,
    row: FactRow<N>,
    groups: &mut BTreeMap<WinKey, Vec<FactRow<N>>>,
) where
    N: Copy,
{
    let key_slot = extent_group_slot(clause.extent);
    if let Some(bound) = row.bindings.iter().find(|entry| entry.slot == key_slot) {
        groups
            .entry(WinKey {
                clause: clause_id,
                id: bound.id,
                span: EvalSpanKey {
                    start: bound.start,
                    end: bound.end,
                },
            })
            .or_default()
            .push(row);
    }
}

/// Route expanded rows for `clause` into stream buffers, window groups, or `on_emit`.
pub(super) fn route_expanded_rows<N, F>(
    clause: &CompiledClause,
    clause_id: ClauseId,
    rows: &mut Vec<FactRow<N>>,
    stream_clauses: &mut BTreeMap<ClauseId, Vec<FactRow<N>>>,
    groups: &mut BTreeMap<WinKey, Vec<FactRow<N>>>,
    mut on_emit: F,
) -> Result<(), WalkError>
where
    N: Copy,
    F: FnMut(FactRow<N>) -> Result<(), WalkError>,
{
    let is_stream = window::clause_has_file_stream(clause) == Flag::Raised;
    for row in rows.drain(..) {
        if is_stream {
            stream_clauses.entry(clause_id).or_default().push(row);
        } else if clause.has_window == Flag::Raised {
            push_window_group(clause, clause_id, row, groups);
        } else {
            on_emit(row)?;
        }
    }
    Ok(())
}

/// Route surviving stream rows into `groups` (if windowed) or directly to `on_row`.
fn dispatch_stream_kept<N, F>(
    clause: &CompiledClause,
    cid: ClauseId,
    kept: Vec<FactRow<N>>,
    groups: &mut BTreeMap<WinKey, Vec<FactRow<N>>>,
    line_starts: &mut Vec<Count>,
    on_row: &mut F,
) -> Result<(), WalkError>
where
    N: Copy,
    F: FnMut(&CompiledClause, ClauseId, FactRow<N>, &mut Vec<Count>) -> Result<(), WalkError>,
{
    let has_group = window::clause_has_group_win(clause) == Flag::Raised;
    for row in kept {
        if has_group {
            push_window_group(clause, cid, row, groups);
        } else {
            on_row(clause, cid, row, line_starts)?;
        }
    }
    Ok(())
}

/// Evaluate buffered file-stream clauses, forwarding group-windowed rows to `groups` and survivors to `on_row`.
fn drain_stream_clauses_with<T, F>(
    tree: &T,
    program: &DirectProgram,
    stream_clauses: BTreeMap<ClauseId, Vec<FactRow<T::Node>>>,
    groups: &mut BTreeMap<WinKey, Vec<FactRow<T::Node>>>,
    input: DrainSource<'_>,
    line_starts: &mut Vec<Count>,
    on_row: &mut F,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
    F: FnMut(&CompiledClause, ClauseId, FactRow<T::Node>, &mut Vec<Count>) -> Result<(), WalkError>,
{
    for (cid, stream_rows) in stream_clauses {
        let clause = program.body.clauses.get(cid.0).ok_or(WalkError::Library)?;
        let kept = window_stream::filter_file_stream_rows(
            tree,
            clause,
            stream_rows,
            input.file,
            input.source,
            line_starts,
        )?;
        dispatch_stream_kept(clause, cid, kept, groups, line_starts, on_row)?;
    }
    Ok(())
}

/// Compiled clause paired with its stable `ClauseId` for window-group emission.
#[derive(Clone, Copy)]
struct WindowClauseTarget<'a> {
    /// Compiled clause definition.
    clause: &'a CompiledClause,
    /// Stable clause identifier in `program.body.clauses`.
    clause_id: ClauseId,
}

/// Filter one window group's rows against `wins` and deliver survivors to `on_row`.
fn emit_window_group_rows<T, F>(
    tree: &T,
    target: WindowClauseTarget<'_>,
    group: Vec<FactRow<T::Node>>,
    wins: &[GroupWinResult<'_>],
    input: DrainSource<'_>,
    line_starts: &mut Vec<Count>,
    on_row: &mut F,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
    F: FnMut(&CompiledClause, ClauseId, FactRow<T::Node>, &mut Vec<Count>) -> Result<(), WalkError>,
{
    let need_lines = row_eval::wins_need_lines(wins) == Flag::Raised;
    for row in group {
        let starts = if need_lines {
            extent::ensure_lines(input.source, line_starts)
        } else {
            &[][..]
        };
        if row_eval::eval_window_row(
            tree,
            wins,
            &target.clause.anc_count_queries,
            &row,
            input.file,
            input.source,
            starts,
        )? == Flag::Raised
        {
            on_row(target.clause, target.clause_id, row, line_starts)?;
        }
    }
    Ok(())
}

/// Evaluate buffered group-windowed rows and deliver surviving rows to `on_row`.
fn drain_window_groups_with<T, F>(
    tree: &T,
    program: &DirectProgram,
    groups: BTreeMap<WinKey, Vec<FactRow<T::Node>>>,
    input: DrainSource<'_>,
    line_starts: &mut Vec<Count>,
    on_row: &mut F,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
    F: FnMut(&CompiledClause, ClauseId, FactRow<T::Node>, &mut Vec<Count>) -> Result<(), WalkError>,
{
    for (group_key, group) in groups {
        let clause = program
            .body
            .clauses
            .get(group_key.clause.0)
            .ok_or(WalkError::Library)?;
        let wins = window_eval::compute_group_wins(
            tree,
            clause,
            &group,
            input.file,
            input.source,
            line_starts,
        );
        emit_window_group_rows(
            tree,
            WindowClauseTarget {
                clause,
                clause_id: group_key.clause,
            },
            group,
            &wins,
            input,
            line_starts,
            on_row,
        )?;
    }
    Ok(())
}

/// Drain deferred file-stream clauses and window groups through one shared emission callback.
pub(super) fn drain_deferred_with<T, F>(
    tree: &T,
    program: &DirectProgram,
    stream_clauses: BTreeMap<ClauseId, Vec<FactRow<T::Node>>>,
    mut groups: BTreeMap<WinKey, Vec<FactRow<T::Node>>>,
    input: DrainSource<'_>,
    line_starts: &mut Vec<Count>,
    mut emit: F,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
    F: FnMut(&CompiledClause, ClauseId, FactRow<T::Node>, &mut Vec<Count>) -> Result<(), WalkError>,
{
    drain_stream_clauses_with(
        tree,
        program,
        stream_clauses,
        &mut groups,
        input,
        line_starts,
        &mut emit,
    )?;
    drain_window_groups_with(tree, program, groups, input, line_starts, &mut emit)
}
