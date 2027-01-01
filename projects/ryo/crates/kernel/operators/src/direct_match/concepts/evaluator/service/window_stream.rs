//! File-preorder stream slot state machines and filtering helpers for `evaluator`.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{
    CompiledStreamBranch, CompiledStreamCond, CondSlotRange, EvalInt, EvalReject, PendingSlotKind,
    PendingStreamSlot, SegmentIndex, SliceRange, StreamEnv, StreamGroupOrdinal,
};
use super::super::types::{
    CompiledStreamSlots, EvalCtx, FactRow, FactView, IndexedFactRow, StreamSlotBuilder,
    StreamSlotCompileScratch, StreamSlotKey, StreamSlotState, WinScalar,
};
use super::{EvaluatorStreamService, extent, row_eval, scalars, window};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{CompiledClause, CompiledCondition};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchValue;
use std::mem;

/// High-water retain capacity for reusable stream slot compilation buffers.
const STREAM_SCRATCH_RETAIN_CAP: usize = 64;
/// Initial capacity for compiled stream slots per clause.
const INITIAL_SLOTS_CAP: usize = 4;
/// Initial capacity for AST traversal stack during stream slot compilation.
const INITIAL_AST_STACK_CAP: usize = 8;

impl<'a> StreamSlotCompileScratch<'a> {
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

    /// Collect all pending stream slot specifications for both sides of `cond`.
    fn collect_cond_pending(&mut self, cond: &'a CompiledCondition) {
        self.pending.clear();
        if self.pending.capacity() > STREAM_SCRATCH_RETAIN_CAP {
            self.pending.shrink_to(STREAM_SCRATCH_RETAIN_CAP);
        }
        let mut rx_cursor = Count(0);
        self.collect_pending_expr(&cond.condition.left, &cond.expr_regexes, &mut rx_cursor);
        self.collect_pending_expr(&cond.condition.right, &cond.expr_regexes, &mut rx_cursor);
    }
}

/// Sort indexed fact rows by preorder key, breaking ties by original arrival index.
fn sort_rows_preorder<N>(mut rows: Vec<FactRow<N>>) -> Vec<FactRow<N>>
where
    N: Copy,
{
    if rows.is_sorted_by_key(window::row_preorder_key) {
        return rows;
    }
    let mut indexed: Vec<IndexedFactRow<N>> = rows
        .drain(..)
        .enumerate()
        .map(|(idx, row)| IndexedFactRow {
            idx: Count(idx),
            row,
        })
        .collect();
    indexed.sort_unstable_by_key(|entry| (window::row_preorder_key(&entry.row), entry.idx));
    indexed.into_iter().map(|entry| entry.row).collect()
}

impl<'s, Owner, T, H> EvaluatorStreamService<'s, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Materialize all pending stream slot specifications into `builder.compiled.slots`.
    fn init_pending_stream_slots(
        &mut self,
        rows: &[FactRow<T::Node>],
        env: StreamEnv<'_>,
        builder: &mut StreamSlotBuilder<'s>,
    ) {
        for &spec in &builder.scratch.pending {
            match spec.kind {
                PendingSlotKind::First => {
                    let value = match rows.first() {
                        Some(first) => self.eval_row_inner(
                            spec.inner,
                            first,
                            env,
                            spec.expr_regexes,
                            spec.rx_offset,
                        ),
                        None => Err(EvalReject::Undefined),
                    };
                    builder
                        .compiled
                        .slots
                        .push(StreamSlotState::First { value });
                }
                PendingSlotKind::Prev => {
                    builder.compiled.slots.push(StreamSlotState::Prev {
                        inner: spec.inner,
                        expr_regexes: spec.expr_regexes,
                        rx_offset: spec.rx_offset,
                        prev: Err(EvalReject::Undefined),
                    });
                }
                PendingSlotKind::PriorCount => {
                    builder.compiled.slots.push(StreamSlotState::PriorCount {
                        inner: spec.inner,
                        expr_regexes: spec.expr_regexes,
                        rx_offset: spec.rx_offset,
                    });
                }
                PendingSlotKind::TotalCount => {
                    builder.compiled.slots.push(StreamSlotState::TotalCount {
                        inner: spec.inner,
                        expr_regexes: spec.expr_regexes,
                        rx_offset: spec.rx_offset,
                    });
                }
            }
        }
    }

    /// Count per-key occurrences across `rows` for one `TotalCount` slot.
    fn populate_one_total_slot(
        &mut self,
        slot_idx: Count,
        inner: &'s MatchValue,
        expr_regexes: &'s [CompiledRegex],
        rx_offset: Count,
        rows: &[FactRow<T::Node>],
        env: StreamEnv<'_>,
        total_counts: &mut FxHashMap<StreamSlotKey, EvalInt>,
    ) {
        for row in rows {
            if let Ok(key) = self.eval_row_inner(inner, row, env, expr_regexes, rx_offset) {
                let entry = total_counts
                    .entry(StreamSlotKey { slot_idx, key })
                    .or_insert(EvalInt(0));
                entry.0 += 1;
            }
        }
    }

    /// Register all conditions in one file-stream `or`-group branch into `builder.compiled`.
    fn register_stream_branch(
        &mut self,
        group_id: StreamGroupOrdinal,
        branch: &'s [CompiledCondition],
        rows: &[FactRow<T::Node>],
        env: StreamEnv<'_>,
        builder: &mut StreamSlotBuilder<'s>,
    ) {
        let branch_start = builder.compiled.conds.len();
        for cond in branch {
            let start = Count(builder.compiled.slots.len());
            builder.scratch.collect_cond_pending(cond);
            self.init_pending_stream_slots(rows, env, builder);
            builder.compiled.conds.push(CompiledStreamCond {
                cond,
                range: CondSlotRange {
                    start,
                    end: Count(builder.compiled.slots.len()),
                },
            });
        }
        builder.compiled.branches.push(CompiledStreamBranch {
            group_id,
            conds: SliceRange {
                start: SegmentIndex(branch_start),
                end: SegmentIndex(builder.compiled.conds.len()),
            },
        });
    }

    /// Compile all file-stream conditions and `or` groups of `clause` into `CompiledStreamSlots`.
    pub(super) fn compile_stream_slots(
        &mut self,
        clause: &'s CompiledClause,
        rows: &[FactRow<T::Node>],
        env: StreamEnv<'_>,
    ) -> CompiledStreamSlots<'s> {
        let mut builder = StreamSlotBuilder {
            compiled: CompiledStreamSlots {
                slots: Vec::with_capacity(INITIAL_SLOTS_CAP),
                prior_seen: FxHashMap::with_hasher(FxBuildHasher),
                total_counts: FxHashMap::with_hasher(FxBuildHasher),
                conds: Vec::with_capacity(clause.conditions.len()),
                top_cond_end: SegmentIndex(0),
                branches: Vec::with_capacity(clause.or_groups.len()),
                group_count: Count(0),
                row_vals: Vec::new(),
            },
            scratch: StreamSlotCompileScratch {
                ast_stack: Vec::with_capacity(INITIAL_AST_STACK_CAP),
                pending: Vec::with_capacity(INITIAL_SLOTS_CAP),
            },
        };
        for cond in &clause.conditions {
            if window::cond_has_file_stream(cond) == Flag::Raised
                && window::cond_has_group_win(cond) == Flag::Lowered
            {
                let start = Count(builder.compiled.slots.len());
                builder.scratch.collect_cond_pending(cond);
                self.init_pending_stream_slots(rows, env, &mut builder);
                builder.compiled.conds.push(CompiledStreamCond {
                    cond,
                    range: CondSlotRange {
                        start,
                        end: Count(builder.compiled.slots.len()),
                    },
                });
            }
        }
        builder.compiled.top_cond_end = SegmentIndex(builder.compiled.conds.len());
        builder.compiled.group_count = Count(
            clause
                .or_groups
                .iter()
                .filter(|group| window::or_group_has_file_stream(group) == Flag::Raised)
                .count(),
        );
        for (group_id, branch) in clause
            .or_groups
            .iter()
            .filter(|group| window::or_group_has_file_stream(group) == Flag::Raised)
            .enumerate()
            .flat_map(|(gi, group)| group.0.iter().map(move |branch| (gi, branch)))
        {
            self.register_stream_branch(
                StreamGroupOrdinal(group_id),
                branch,
                rows,
                env,
                &mut builder,
            );
        }
        let mut compiled = builder.compiled;
        let slot_count = compiled.slots.len();
        compiled.row_vals = Vec::with_capacity(slot_count);
        let mut total_counts = mem::take(&mut compiled.total_counts);
        for slot_idx in 0..slot_count {
            let Some(StreamSlotState::TotalCount {
                inner,
                expr_regexes,
                rx_offset,
            }) = compiled.slots.get(slot_idx)
            else {
                continue;
            };
            self.populate_one_total_slot(
                Count(slot_idx),
                inner,
                expr_regexes,
                *rx_offset,
                rows,
                env,
                &mut total_counts,
            );
        }
        compiled.total_counts = total_counts;
        compiled
    }

    /// Advance all stream slot state machines once for `row`, populating `compiled.row_vals`.
    fn step_stream_slots(
        &mut self,
        compiled: &mut CompiledStreamSlots<'s>,
        row: &FactRow<T::Node>,
        env: StreamEnv<'_>,
    ) {
        compiled.row_vals.clear();
        for (slot_idx, slot) in compiled.slots.iter_mut().enumerate() {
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
                    let cur = self.eval_row_inner(inner, row, env, expr_regexes, *rx_offset);
                    mem::replace(prev, cur)
                }
                StreamSlotState::PriorCount {
                    inner,
                    expr_regexes,
                    rx_offset,
                } => match self.eval_row_inner(inner, row, env, expr_regexes, *rx_offset) {
                    Ok(key) => {
                        let entry = compiled
                            .prior_seen
                            .entry(StreamSlotKey {
                                slot_idx: Count(slot_idx),
                                key,
                            })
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
                } => match self.eval_row_inner(inner, row, env, expr_regexes, *rx_offset) {
                    Ok(key) => {
                        let total = match compiled.total_counts.get(&StreamSlotKey {
                            slot_idx: Count(slot_idx),
                            key,
                        }) {
                            Some(&count) => count,
                            None => EvalInt(0),
                        };
                        Ok(WinScalar::Number(total))
                    }
                    Err(err) => Err(err),
                },
            };
            compiled.row_vals.push(val);
        }
    }

    /// Evaluate every condition in `cond_range` against `row` and `compiled.row_vals`.
    fn stream_cond_slice_holds(
        &mut self,
        compiled: &CompiledStreamSlots<'s>,
        cond_range: SliceRange,
        row: &FactRow<T::Node>,
        env: StreamEnv<'_>,
    ) -> Result<Flag, WalkError> {
        for idx in cond_range.start.0..cond_range.end.0 {
            let Some(&entry) = compiled.conds.get(idx) else {
                continue;
            };
            self.collect_ops_for_slots(&entry.cond.meta.op_slots, &row.bindings);
            self.collect_child_counts_for_cond(entry.cond, &row.bindings);
            let ctx = EvalCtx {
                bindings: &row.bindings,
                source: self.bufs.source,
                file: self.bufs.file,
                line_starts: &self.bufs.line_starts,
                facts: FactView::Shared(&row.facts),
                ops: &self.bufs.eval.ops,
                anc_counts: &row.anc_counts,
                anc_count_queries: env.anc_count_queries,
                child_counts: &self.bufs.eval.child_counts,
                window: Err(EvalReject::Undefined),
            };
            let slice = match compiled
                .row_vals
                .get(entry.range.start.0..entry.range.end.0)
            {
                Some(vals) => vals,
                None => &[],
            };
            if row_eval::eval_result_to_flag(
                self.bufs
                    .eval
                    .cond_scratch
                    .eval_cond_with_windows(entry.cond, &ctx, slice),
            )? == Flag::Lowered
            {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    /// Return whether all top-level stream conditions and stream `or` groups hold for `row`.
    fn stream_row_passes_filters(
        &mut self,
        compiled: &CompiledStreamSlots<'s>,
        row: &FactRow<T::Node>,
        env: StreamEnv<'_>,
    ) -> Result<Flag, WalkError> {
        let top = SliceRange {
            start: SegmentIndex(0),
            end: compiled.top_cond_end,
        };
        if self.stream_cond_slice_holds(compiled, top, row, env)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
        if compiled.group_count.0 == 0 {
            return Ok(Flag::Raised);
        }
        let mut cur_group = StreamGroupOrdinal(0);
        let mut group_ok = Flag::Lowered;
        let mut seen_groups = 0_usize;
        for (branch_idx, &branch) in compiled.branches.iter().enumerate() {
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
                && self.stream_cond_slice_holds(compiled, branch.conds, row, env)? == Flag::Raised
            {
                group_ok = Flag::Raised;
            }
        }
        if seen_groups < compiled.group_count.0 || group_ok == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
        Ok(Flag::Raised)
    }

    /// Sort `rows` in file preorder and filter them in place through all file-stream conditions and `or` groups.
    pub(super) fn filter_file_stream_rows(
        &mut self,
        clause: &'s CompiledClause,
        rows: Vec<FactRow<T::Node>>,
    ) -> Result<Vec<FactRow<T::Node>>, WalkError> {
        if rows.is_empty() {
            return Ok(rows);
        }
        let mut rows = sort_rows_preorder(rows);
        let need_lines = clause.conditions.iter().any(|cond| {
            cond.meta.has_file_stream == Flag::Raised && cond.meta.needs_lines == Flag::Raised
        }) || clause
            .or_groups
            .iter()
            .filter(|group| window::or_group_has_file_stream(group) == Flag::Raised)
            .flat_map(|group| group.0.iter())
            .flat_map(|branch| branch.iter())
            .any(|cond| cond.meta.needs_lines == Flag::Raised);
        if need_lines {
            extent::populate_lines(self.bufs.source, &mut self.bufs.line_starts);
        }
        let env = StreamEnv {
            anc_count_queries: &clause.anc_count_queries,
        };
        let mut compiled = self.compile_stream_slots(clause, &rows, env);
        let mut write = 0_usize;
        for read in 0..rows.len() {
            let Some(row) = rows.get(read) else {
                break;
            };
            self.step_stream_slots(&mut compiled, row, env);
            let keep = self.stream_row_passes_filters(&compiled, row, env)?;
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
}
