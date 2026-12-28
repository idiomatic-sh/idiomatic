//! File-preorder stream slot state machines and filtering helpers for `evaluator`.

use super::super::types::{EvalCtx, EvalInt, EvalReject, FactRow, FactView, WinScalar};
use super::window::{CondSlotRange, StreamEnv, StreamSlotState};
use super::window_eval::StreamEvalScratch;
use super::{condition, extent, row_eval, scalars, window};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{CompiledClause, CompiledCondition, FileContext, SourceBytes};
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchValue;
use std::mem;

/// High-water retain capacity for reusable stream slot compilation buffers.
const STREAM_SCRATCH_RETAIN_CAP: usize = 64;

/// Half-open `[start, end)` range inside a flat CSR vector.
#[derive(Clone, Copy)]
struct SliceRange {
    /// Inclusive start index.
    start: usize,
    /// Exclusive end index.
    end: usize,
}

/// Discriminant for a pending stream operator discovered during pure AST collection.
#[derive(Clone, Copy)]
enum PendingSlotKind {
    /// `FirstInFile(inner)`.
    First,
    /// `PrevInFile(inner)`.
    Prev,
    /// `PriorCountInFile(inner)`.
    PriorCount,
    /// `CountInFile(inner)`.
    TotalCount,
}

/// Pending stream slot specification awaiting initialization against `rows`.
#[derive(Clone, Copy)]
struct PendingStreamSlot<'a> {
    /// Stream operator kind.
    kind: PendingSlotKind,
    /// Inner expression evaluated per row.
    inner: &'a MatchValue,
    /// Inline regex table for `inner`.
    expr_regexes: &'a [CompiledRegex],
    /// Starting regex cursor offset for `inner`.
    rx_offset: Count,
}

/// One compiled `or`-group branch tagged with its owning group ordinal.
#[derive(Clone, Copy)]
struct CompiledStreamBranch {
    /// Owning stream `or`-group ordinal.
    group_id: usize,
    /// Slice range of conditions in `CompiledStreamSlots::conds`.
    conds: SliceRange,
}

/// Flat CSR representation of registered file-stream slot state machines and condition ranges.
struct CompiledStreamSlots<'a> {
    /// Ordered slot state machines stepped once per row.
    slots: Vec<StreamSlotState<'a>>,
    /// Shared prior-occurrence map keyed by `(slot_idx, key)` for all `PriorCountInFile` slots.
    prior_seen: FxHashMap<(usize, WinScalar), EvalInt>,
    /// Shared total-occurrence map keyed by `(slot_idx, key)` for all `CountInFile` slots.
    total_counts: FxHashMap<(usize, WinScalar), EvalInt>,
    /// Flat list of all stream conditions (top-level followed by `or`-group branch conditions).
    conds: Vec<(&'a CompiledCondition, CondSlotRange)>,
    /// Exclusive end index of top-level stream conditions inside `conds`.
    top_cond_end: usize,
    /// Flat list of `or`-group branches in ascending `group_id` order.
    branches: Vec<CompiledStreamBranch>,
    /// Number of active stream `or` groups.
    group_count: usize,
}

/// Builder compiling file-stream slots into a flat CSR `CompiledStreamSlots` structure.
struct StreamSlotBuilder<'a, 't, 'r, 's, T: SyntaxTreeServicePort> {
    /// Live syntax tree for evaluating `FirstInFile` and `CountInFile` initial states.
    tree: &'t T,
    /// File-ordered rows for the clause.
    rows: &'r [FactRow<T::Node>],
    /// Borrowed file metadata and line-start index.
    env: StreamEnv<'t>,
    /// Accumulated compiled slots and CSR condition tables.
    compiled: CompiledStreamSlots<'a>,
    /// Borrowed reusable evaluation scratch buffers.
    scratch: &'s mut StreamEvalScratch<'a, T::Node>,
    /// Reusable AST traversal stack for pure slot collection.
    ast_stack: Vec<&'a MatchValue>,
    /// Reusable pending slot buffer for one condition.
    pending: Vec<PendingStreamSlot<'a>>,
}

impl<'a, T> StreamSlotBuilder<'a, '_, '_, '_, T>
where
    T: SyntaxTreeServicePort,
{
    /// Walk `expr` with a pure AST worklist and append pending stream slot specs to `self.pending`.
    fn collect_pending_expr(
        &mut self,
        expr: &'a MatchValue,
        expr_regexes: &'a [CompiledRegex],
        rx_cursor: &mut Count,
    ) {
        self.ast_stack.clear();
        if self.ast_stack.capacity() > STREAM_SCRATCH_RETAIN_CAP {
            self.ast_stack.shrink_to(STREAM_SCRATCH_RETAIN_CAP);
        }
        self.ast_stack.push(expr);
        while let Some(cur) = self.ast_stack.pop() {
            match cur {
                MatchValue::FirstInFile(inner) => {
                    let rx_offset = *rx_cursor;
                    rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                    self.pending.push(PendingStreamSlot {
                        kind: PendingSlotKind::First,
                        inner,
                        expr_regexes,
                        rx_offset,
                    });
                }
                MatchValue::PrevInFile(inner) => {
                    let rx_offset = *rx_cursor;
                    rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                    self.pending.push(PendingStreamSlot {
                        kind: PendingSlotKind::Prev,
                        inner,
                        expr_regexes,
                        rx_offset,
                    });
                }
                MatchValue::PriorCountInFile(inner) => {
                    let rx_offset = *rx_cursor;
                    rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                    self.pending.push(PendingStreamSlot {
                        kind: PendingSlotKind::PriorCount,
                        inner,
                        expr_regexes,
                        rx_offset,
                    });
                }
                MatchValue::CountInFile(inner) => {
                    let rx_offset = *rx_cursor;
                    rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                    self.pending.push(PendingStreamSlot {
                        kind: PendingSlotKind::TotalCount,
                        inner,
                        expr_regexes,
                        rx_offset,
                    });
                }
                MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
                    rx_cursor.0 += 1;
                    self.ast_stack.push(inner);
                }
                MatchValue::Tuple(items) => self.ast_stack.extend(items.iter().rev()),
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner) => self.ast_stack.push(inner),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    self.ast_stack.push(rhs);
                    self.ast_stack.push(lhs);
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
    }

    /// Materialize all pending stream slot specifications in `self.pending` into `self.compiled.slots`.
    fn init_pending_slots(&mut self) {
        let count = self.pending.len();
        for idx in 0..count {
            let Some(&spec) = self.pending.get(idx) else {
                continue;
            };
            match spec.kind {
                PendingSlotKind::First => {
                    let value = match self.rows.first() {
                        Some(first) => self.scratch.eval_row_inner(
                            self.tree,
                            spec.inner,
                            first,
                            self.env,
                            spec.expr_regexes,
                            spec.rx_offset,
                        ),
                        None => Err(EvalReject::Undefined),
                    };
                    self.compiled.slots.push(StreamSlotState::First { value });
                }
                PendingSlotKind::Prev => {
                    self.compiled.slots.push(StreamSlotState::Prev {
                        inner: spec.inner,
                        expr_regexes: spec.expr_regexes,
                        rx_offset: spec.rx_offset,
                        prev: Err(EvalReject::Undefined),
                    });
                }
                PendingSlotKind::PriorCount => {
                    self.compiled.slots.push(StreamSlotState::PriorCount {
                        inner: spec.inner,
                        expr_regexes: spec.expr_regexes,
                        rx_offset: spec.rx_offset,
                    });
                }
                PendingSlotKind::TotalCount => {
                    self.compiled.slots.push(StreamSlotState::TotalCount {
                        inner: spec.inner,
                        expr_regexes: spec.expr_regexes,
                        rx_offset: spec.rx_offset,
                    });
                }
            }
        }
    }

    /// Count per-key occurrences across `self.rows` for one `TotalCount` slot.
    fn populate_one_total_slot(
        &mut self,
        slot_idx: usize,
        inner: &'a MatchValue,
        expr_regexes: &'a [CompiledRegex],
        rx_offset: Count,
    ) {
        for row in self.rows {
            if let Ok(key) = self.scratch.eval_row_inner(
                self.tree,
                inner,
                row,
                self.env,
                expr_regexes,
                rx_offset,
            ) {
                let entry = self
                    .compiled
                    .total_counts
                    .entry((slot_idx, key))
                    .or_insert(EvalInt(0));
                entry.0 += 1;
            }
        }
    }

    /// Populate `self.compiled.total_counts` for every registered `TotalCount` slot.
    fn populate_total_counts(&mut self) {
        let slot_count = self.compiled.slots.len();
        for slot_idx in 0..slot_count {
            let Some(StreamSlotState::TotalCount {
                inner,
                expr_regexes,
                rx_offset,
            }) = self.compiled.slots.get(slot_idx)
            else {
                continue;
            };
            let (inner, expr_regexes, rx_offset) = (*inner, *expr_regexes, *rx_offset);
            self.populate_one_total_slot(slot_idx, inner, expr_regexes, rx_offset);
        }
    }

    /// Register all stream slots for `cond` and record `(cond, range)` in `self.compiled.conds`.
    fn register_cond(&mut self, cond: &'a CompiledCondition) {
        let start = Count(self.compiled.slots.len());
        self.pending.clear();
        if self.pending.capacity() > STREAM_SCRATCH_RETAIN_CAP {
            self.pending.shrink_to(STREAM_SCRATCH_RETAIN_CAP);
        }
        let mut rx_cursor = Count(0);
        self.collect_pending_expr(&cond.condition.left, &cond.expr_regexes, &mut rx_cursor);
        self.collect_pending_expr(&cond.condition.right, &cond.expr_regexes, &mut rx_cursor);
        self.init_pending_slots();
        let range = CondSlotRange {
            start,
            end: Count(self.compiled.slots.len()),
        };
        self.compiled.conds.push((cond, range));
    }

    /// Register all conditions of one `or` branch and append its branch slice for `group_id`.
    fn register_branch(&mut self, group_id: usize, branch: &'a [CompiledCondition]) {
        let branch_start = self.compiled.conds.len();
        for cond in branch {
            let start = Count(self.compiled.slots.len());
            self.pending.clear();
            if self.pending.capacity() > STREAM_SCRATCH_RETAIN_CAP {
                self.pending.shrink_to(STREAM_SCRATCH_RETAIN_CAP);
            }
            let mut rx_cursor = Count(0);
            self.collect_pending_expr(&cond.condition.left, &cond.expr_regexes, &mut rx_cursor);
            self.collect_pending_expr(&cond.condition.right, &cond.expr_regexes, &mut rx_cursor);
            self.init_pending_slots();
            let range = CondSlotRange {
                start,
                end: Count(self.compiled.slots.len()),
            };
            self.compiled.conds.push((cond, range));
        }
        self.compiled.branches.push(CompiledStreamBranch {
            group_id,
            conds: SliceRange {
                start: branch_start,
                end: self.compiled.conds.len(),
            },
        });
    }
}

/// Stateful per-file stream runner stepping compiled slot state machines and evaluating filters.
struct StreamRunner<'a, 't, 's, T: SyntaxTreeServicePort> {
    /// Live syntax tree.
    tree: &'t T,
    /// Borrowed file metadata and line-start index.
    env: StreamEnv<'t>,
    /// Compiled stream slots and CSR condition tables.
    compiled: CompiledStreamSlots<'a>,
    /// Borrowed reusable operator/child-count evaluation scratch buffers.
    scratch: &'s mut StreamEvalScratch<'a, T::Node>,
    /// Current row's stepped slot values aligned 1:1 with `compiled.slots`.
    row_vals: Vec<Result<WinScalar, EvalReject>>,
}

impl<T> StreamRunner<'_, '_, '_, T>
where
    T: SyntaxTreeServicePort,
{
    /// Advance all stream slot state machines once for `row`, storing results in `self.row_vals`.
    fn step_all(&mut self, row: &FactRow<T::Node>) {
        self.row_vals.clear();
        if self.row_vals.capacity() > STREAM_SCRATCH_RETAIN_CAP
            && self.compiled.slots.len() <= STREAM_SCRATCH_RETAIN_CAP
        {
            self.row_vals.shrink_to(STREAM_SCRATCH_RETAIN_CAP);
        }
        for (slot_idx, slot) in self.compiled.slots.iter_mut().enumerate() {
            let val = match slot {
                StreamSlotState::First { value } => match value {
                    Ok(scalar) => Ok(scalar.share()),
                    Err(err) => Err(*err),
                },
                StreamSlotState::Prev {
                    inner,
                    expr_regexes,
                    rx_offset,
                    prev,
                } => {
                    let cur = self.scratch.eval_row_inner(
                        self.tree,
                        inner,
                        row,
                        self.env,
                        expr_regexes,
                        *rx_offset,
                    );
                    mem::replace(prev, cur)
                }
                StreamSlotState::PriorCount {
                    inner,
                    expr_regexes,
                    rx_offset,
                } => match self.scratch.eval_row_inner(
                    self.tree,
                    inner,
                    row,
                    self.env,
                    expr_regexes,
                    *rx_offset,
                ) {
                    Ok(key) => {
                        let entry = self
                            .compiled
                            .prior_seen
                            .entry((slot_idx, key))
                            .or_insert(EvalInt(0));
                        let prior = *entry;
                        entry.0 += 1;
                        Ok(WinScalar::Number(prior))
                    }
                    Err(err) => Err(err),
                },
                StreamSlotState::TotalCount {
                    inner,
                    expr_regexes,
                    rx_offset,
                } => match self.scratch.eval_row_inner(
                    self.tree,
                    inner,
                    row,
                    self.env,
                    expr_regexes,
                    *rx_offset,
                ) {
                    Ok(key) => {
                        let total = match self.compiled.total_counts.get(&(slot_idx, key)) {
                            Some(&count) => count,
                            None => EvalInt(0),
                        };
                        Ok(WinScalar::Number(total))
                    }
                    Err(err) => Err(err),
                },
            };
            self.row_vals.push(val);
        }
    }

    /// Evaluate every condition in `cond_range` against `row` and `self.row_vals`.
    fn cond_slice_holds(
        &mut self,
        cond_range: SliceRange,
        row: &FactRow<T::Node>,
    ) -> Result<Flag, WalkError> {
        for idx in cond_range.start..cond_range.end {
            let Some(&(cond, range)) = self.compiled.conds.get(idx) else {
                continue;
            };
            self.scratch
                .collect_ops_for_slots(self.tree, &cond.meta.op_slots, &row.bindings);
            self.scratch
                .collect_child_counts_for_cond(self.tree, cond, &row.bindings);
            let ctx = EvalCtx {
                bindings: &row.bindings,
                source: self.env.src,
                file: self.env.file,
                line_starts: self.env.starts,
                facts: FactView::Shared(&row.facts),
                ops: &self.scratch.ops,
                anc_counts: &row.anc_counts,
                anc_count_queries: self.env.anc_count_queries,
                child_counts: &self.scratch.child_counts,
                window: Err(EvalReject::Undefined),
            };
            let slice = match self.row_vals.get(range.start.0..range.end.0) {
                Some(vals) => vals,
                None => &[],
            };
            if row_eval::eval_result_to_flag(condition::eval_cond_with_windows(
                cond,
                &ctx,
                slice,
                &mut self.scratch.cond_scratch,
            ))? == Flag::Lowered
            {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    /// Return whether all top-level stream conditions and stream `or` groups hold for `row`.
    fn passes_filters(&mut self, row: &FactRow<T::Node>) -> Result<Flag, WalkError> {
        let top = SliceRange {
            start: 0,
            end: self.compiled.top_cond_end,
        };
        if self.cond_slice_holds(top, row)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
        if self.compiled.group_count == 0 {
            return Ok(Flag::Raised);
        }
        let mut cur_group = 0_usize;
        let mut group_ok = Flag::Lowered;
        let mut seen_groups = 0_usize;
        let branch_count = self.compiled.branches.len();
        for branch_idx in 0..branch_count {
            let Some(&branch) = self.compiled.branches.get(branch_idx) else {
                continue;
            };
            if branch_idx == 0 {
                cur_group = branch.group_id;
                seen_groups = 1;
            } else if branch.group_id != cur_group {
                if group_ok == Flag::Lowered {
                    return Ok(Flag::Lowered);
                }
                cur_group = branch.group_id;
                group_ok = Flag::Lowered;
                seen_groups += 1;
            } else {
                // Continue evaluating remaining branches in the same `or` group.
            }
            if group_ok == Flag::Lowered
                && self.cond_slice_holds(branch.conds, row)? == Flag::Raised
            {
                group_ok = Flag::Raised;
            }
        }
        if seen_groups < self.compiled.group_count || group_ok == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
        Ok(Flag::Raised)
    }
}

/// Sort indexed fact rows by preorder key, breaking ties by original index.
///
/// Parameterized only by `N` (not `T`) to avoid duplicate `core::slice::sort` instantiations.
fn sort_indexed_fact_rows<N>(indexed: &mut [(usize, FactRow<N>)])
where
    N: Copy,
{
    indexed.sort_unstable_by_key(|(idx, row)| (window::row_preorder_key(row), *idx));
}

/// Sort `rows` in file preorder and filter them in place through all file-stream conditions and `or` groups.
pub(super) fn filter_file_stream_rows<'a, T>(
    tree: &T,
    clause: &'a CompiledClause,
    mut rows: Vec<FactRow<T::Node>>,
    file: FileContext<'_>,
    src: SourceBytes<'_>,
    line_starts: &mut Vec<Count>,
    scratch: &mut StreamEvalScratch<'a, T::Node>,
) -> Result<Vec<FactRow<T::Node>>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    if rows.is_empty() {
        return Ok(rows);
    }
    if !rows.is_sorted_by_key(window::row_preorder_key) {
        let mut indexed: Vec<(usize, FactRow<T::Node>)> = rows.into_iter().enumerate().collect();
        sort_indexed_fact_rows(&mut indexed);
        rows = indexed.into_iter().map(|(_, row)| row).collect();
    }
    let need_lines = clause.conditions.iter().any(|cond| {
        cond.meta.has_file_stream == Flag::Raised && cond.meta.needs_lines == Flag::Raised
    }) || clause
        .or_groups
        .iter()
        .filter(|group| window::or_group_has_file_stream(group) == Flag::Raised)
        .flat_map(|group| group.0.iter())
        .flat_map(|branch| branch.iter())
        .any(|cond| cond.meta.needs_lines == Flag::Raised);
    let starts = if need_lines {
        extent::ensure_lines(src, line_starts)
    } else {
        &[][..]
    };
    let env = StreamEnv {
        file,
        src,
        starts,
        anc_count_queries: &clause.anc_count_queries,
    };
    let mut builder = StreamSlotBuilder {
        tree,
        rows: &rows,
        env,
        compiled: CompiledStreamSlots {
            slots: Vec::with_capacity(4),
            prior_seen: FxHashMap::default(),
            total_counts: FxHashMap::default(),
            conds: Vec::with_capacity(clause.conditions.len()),
            top_cond_end: 0,
            branches: Vec::with_capacity(clause.or_groups.len()),
            group_count: 0,
        },
        scratch,
        ast_stack: Vec::with_capacity(8),
        pending: Vec::with_capacity(4),
    };
    for cond in &clause.conditions {
        if window::cond_has_file_stream(cond) == Flag::Raised
            && window::cond_has_group_win(cond) == Flag::Lowered
        {
            builder.register_cond(cond);
        }
    }
    builder.compiled.top_cond_end = builder.compiled.conds.len();
    builder.compiled.group_count = clause
        .or_groups
        .iter()
        .filter(|group| window::or_group_has_file_stream(group) == Flag::Raised)
        .count();
    for (group_id, branch) in clause
        .or_groups
        .iter()
        .filter(|group| window::or_group_has_file_stream(group) == Flag::Raised)
        .enumerate()
        .flat_map(|(gi, group)| group.0.iter().map(move |branch| (gi, branch)))
    {
        builder.register_branch(group_id, branch);
    }
    builder.populate_total_counts();
    let slot_cap = builder.compiled.slots.len();
    let mut runner = StreamRunner {
        tree,
        env,
        compiled: builder.compiled,
        scratch: builder.scratch,
        row_vals: Vec::with_capacity(slot_cap),
    };
    let mut write = 0_usize;
    for read in 0..rows.len() {
        let Some(row) = rows.get(read) else {
            break;
        };
        runner.step_all(row);
        let keep = runner.passes_filters(row)?;
        if keep == Flag::Raised {
            if write != read {
                rows.swap(write, read);
            }
            write += 1;
        }
    }
    rows.truncate(write);
    Ok(rows)
}
