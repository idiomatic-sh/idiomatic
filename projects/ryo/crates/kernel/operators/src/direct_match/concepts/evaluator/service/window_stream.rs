//! File-preorder stream slot state machines and filtering helpers for `evaluator`.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{
    CompiledStreamBranch, CompiledStreamCond, EvalInt, EvalReject, IdxRange, PendingSlotKind,
    PendingStreamSlot, PoolSlotIdx, StreamSlotExpr,
};
use super::super::types::{
    BindingSource, CompiledStreamSlots, FactRow, IndexedFactRow, StreamSlotBuilder,
    StreamSlotCompileScratch, StreamSlotKey, StreamSlotState, WinScalar,
};
use super::{EvaluatorStreamService, extent, scalars, window};
use crate::direct_match::concepts::program_ir::schema::AncCountQuery;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{BoundSlot, CompiledClause, CompiledCondition};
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
            let slot_spec = match cur {
                MatchValue::FirstInFile(inner) => Some((PendingSlotKind::First, inner)),
                MatchValue::PrevInFile(inner) => Some((PendingSlotKind::Prev, inner)),
                MatchValue::PriorCountInFile(inner) => Some((PendingSlotKind::PriorCount, inner)),
                MatchValue::CountInFile(inner) => Some((PendingSlotKind::TotalCount, inner)),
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
                | MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_)
                | MatchValue::Add(..)
                | MatchValue::Subtract(..) => None,
            };
            if let Some((kind, inner)) = slot_spec {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                self.pending.push(PendingStreamSlot {
                    kind,
                    expr: StreamSlotExpr {
                        inner,
                        expr_regexes,
                        rx_offset,
                    },
                });
                continue;
            }
            if matches!(
                cur,
                MatchValue::CountMatches(..) | MatchValue::DistinctMatches(..)
            ) {
                rx_cursor.0 += 1;
            }
            scalars::push_compound_children(cur, &mut self.ast_stack);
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

/// Sort indexed fact rows by preorder key, breaking ties by original arrival index and reusing `rows`.
fn sort_rows_preorder<N>(
    mut rows: Vec<FactRow<N>>,
    binding_pool: &[BoundSlot<N>],
) -> Vec<FactRow<N>>
where
    N: Copy,
{
    if rows.is_sorted_by_key(|&row| window::row_preorder_key(row, binding_pool)) {
        return rows;
    }
    let mut indexed: Vec<IndexedFactRow<N>> = rows
        .drain(..)
        .enumerate()
        .map(|(idx, row)| {
            let ordinal = match u32::try_from(idx) {
                Ok(val) => PoolSlotIdx(val),
                Err(_) => PoolSlotIdx(u32::MAX),
            };
            IndexedFactRow { idx: ordinal, row }
        })
        .collect();
    indexed.sort_unstable_by_key(|entry| {
        (window::row_preorder_key(entry.row, binding_pool), entry.idx)
    });
    rows.extend(indexed.into_iter().map(|entry| entry.row));
    rows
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
        anc_count_queries: &[AncCountQuery],
        builder: &mut StreamSlotBuilder<'s>,
    ) {
        for &spec in &builder.scratch.pending {
            let state = match spec.kind {
                PendingSlotKind::First => StreamSlotState::First(match rows.first() {
                    Some(&first) => {
                        let mut rx = spec.expr.rx_offset;
                        self.eval_row_scalar(
                            spec.expr.inner,
                            first,
                            anc_count_queries,
                            spec.expr.expr_regexes,
                            &mut rx,
                        )
                    }
                    None => Err(EvalReject::Undefined),
                }),
                PendingSlotKind::Prev => StreamSlotState::Prev {
                    expr: spec.expr,
                    prev: Err(EvalReject::Undefined),
                },
                PendingSlotKind::PriorCount => StreamSlotState::PriorCount(spec.expr),
                PendingSlotKind::TotalCount => StreamSlotState::TotalCount(spec.expr),
            };
            builder.compiled.slots.push(state);
        }
    }

    /// Count per-key occurrences across `rows` for one `TotalCount` slot.
    fn populate_one_total_slot(
        &mut self,
        slot_idx: Count,
        expr: StreamSlotExpr<'s>,
        rows: &[FactRow<T::Node>],
        anc_count_queries: &[AncCountQuery],
        total_counts: &mut FxHashMap<StreamSlotKey, EvalInt>,
    ) {
        for &row in rows {
            let mut rx = expr.rx_offset;
            if let Ok(key) = self.eval_row_scalar(
                expr.inner,
                row,
                anc_count_queries,
                expr.expr_regexes,
                &mut rx,
            ) {
                total_counts
                    .entry(StreamSlotKey { slot_idx, key })
                    .or_insert(EvalInt(0))
                    .0 += 1;
            }
        }
    }

    /// Register all conditions in one file-stream `or`-group branch into `builder.compiled`.
    fn register_stream_branch(
        &mut self,
        group_id: Count,
        branch: &'s [CompiledCondition],
        rows: &[FactRow<T::Node>],
        anc_count_queries: &[AncCountQuery],
        builder: &mut StreamSlotBuilder<'s>,
    ) {
        let branch_start = builder.compiled.conds.len();
        for cond in branch {
            let start = Count(builder.compiled.slots.len());
            builder.scratch.collect_cond_pending(cond);
            self.init_pending_stream_slots(rows, anc_count_queries, builder);
            builder.compiled.conds.push(CompiledStreamCond {
                cond,
                range: IdxRange {
                    start,
                    end: Count(builder.compiled.slots.len()),
                },
            });
        }
        builder.compiled.branches.push(CompiledStreamBranch {
            group_id,
            conds: IdxRange {
                start: Count(branch_start),
                end: Count(builder.compiled.conds.len()),
            },
        });
    }

    /// Compile all file-stream conditions and `or` groups of `clause` into `CompiledStreamSlots`.
    pub(super) fn compile_stream_slots(
        &mut self,
        clause: &'s CompiledClause,
        rows: &[FactRow<T::Node>],
        anc_count_queries: &[AncCountQuery],
    ) -> CompiledStreamSlots<'s> {
        let mut builder = StreamSlotBuilder {
            compiled: CompiledStreamSlots {
                slots: Vec::with_capacity(INITIAL_SLOTS_CAP),
                prior_seen: FxHashMap::with_hasher(FxBuildHasher),
                total_counts: FxHashMap::with_hasher(FxBuildHasher),
                conds: Vec::with_capacity(clause.conditions.len()),
                top_cond_end: Count(0),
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
            if cond.meta.has_file_stream == Flag::Raised && cond.meta.has_group_win == Flag::Lowered
            {
                let start = Count(builder.compiled.slots.len());
                builder.scratch.collect_cond_pending(cond);
                self.init_pending_stream_slots(rows, anc_count_queries, &mut builder);
                builder.compiled.conds.push(CompiledStreamCond {
                    cond,
                    range: IdxRange {
                        start,
                        end: Count(builder.compiled.slots.len()),
                    },
                });
            }
        }
        builder.compiled.top_cond_end = Count(builder.compiled.conds.len());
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
                Count(group_id),
                branch,
                rows,
                anc_count_queries,
                &mut builder,
            );
        }
        let mut compiled = builder.compiled;
        compiled.row_vals = Vec::with_capacity(compiled.slots.len());
        let mut total_counts = mem::take(&mut compiled.total_counts);
        for slot_idx in 0..compiled.slots.len() {
            if let Some(&StreamSlotState::TotalCount(expr)) = compiled.slots.get(slot_idx) {
                self.populate_one_total_slot(
                    Count(slot_idx),
                    expr,
                    rows,
                    anc_count_queries,
                    &mut total_counts,
                );
            }
        }
        compiled.total_counts = total_counts;
        compiled
    }

    /// Advance all stream slot state machines once for `row`, populating `compiled.row_vals`.
    fn step_stream_slots(
        &mut self,
        compiled: &mut CompiledStreamSlots<'s>,
        row: FactRow<T::Node>,
        anc_count_queries: &[AncCountQuery],
    ) {
        compiled.row_vals.clear();
        for (slot_idx, slot) in compiled.slots.iter_mut().enumerate() {
            let val = match slot {
                StreamSlotState::First(value) => {
                    value.as_ref().map(WinScalar::share).map_err(|&err| err)
                }
                StreamSlotState::Prev { expr, prev } => {
                    let mut rx = expr.rx_offset;
                    let cur = self.eval_row_scalar(
                        expr.inner,
                        row,
                        anc_count_queries,
                        expr.expr_regexes,
                        &mut rx,
                    );
                    mem::replace(prev, cur)
                }
                StreamSlotState::PriorCount(expr) => {
                    let mut rx = expr.rx_offset;
                    self.eval_row_scalar(
                        expr.inner,
                        row,
                        anc_count_queries,
                        expr.expr_regexes,
                        &mut rx,
                    )
                    .map(|key| {
                        let entry = compiled
                            .prior_seen
                            .entry(StreamSlotKey {
                                slot_idx: Count(slot_idx),
                                key,
                            })
                            .or_insert(EvalInt(0));
                        let prior = *entry;
                        entry.0 += 1;
                        WinScalar::Number(prior)
                    })
                }
                StreamSlotState::TotalCount(expr) => {
                    let mut rx = expr.rx_offset;
                    self.eval_row_scalar(
                        expr.inner,
                        row,
                        anc_count_queries,
                        expr.expr_regexes,
                        &mut rx,
                    )
                    .map(|key| {
                        let total = match compiled.total_counts.get(&StreamSlotKey {
                            slot_idx: Count(slot_idx),
                            key,
                        }) {
                            Some(&count) => count,
                            None => EvalInt(0),
                        };
                        WinScalar::Number(total)
                    })
                }
            };
            compiled.row_vals.push(val);
        }
    }

    /// Evaluate every condition in `cond_range` against `row` and `compiled.row_vals`.
    fn stream_cond_slice_holds(
        &mut self,
        compiled: &CompiledStreamSlots<'s>,
        cond_range: IdxRange,
        row: FactRow<T::Node>,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<Flag, WalkError> {
        let source = BindingSource::Pooled {
            bindings: row.bindings,
            anc_counts: row.anc_counts,
        };
        for idx in cond_range.start.0..cond_range.end.0 {
            let Some(&entry) = compiled.conds.get(idx) else {
                continue;
            };
            let slice = match compiled
                .row_vals
                .get(entry.range.start.0..entry.range.end.0)
            {
                Some(vals) => vals,
                None => &[],
            };
            if self.eval_prepared_cond(entry.cond, source, row.facts, anc_count_queries, slice)?
                == Flag::Lowered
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
        row: FactRow<T::Node>,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<Flag, WalkError> {
        let top = IdxRange {
            start: Count(0),
            end: compiled.top_cond_end,
        };
        if self.stream_cond_slice_holds(compiled, top, row, anc_count_queries)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
        if compiled.group_count.0 == 0 {
            return Ok(Flag::Raised);
        }
        let mut cur_group = Count(0);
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
                // Remaining branches in the same `or` group.
            }
            if group_ok == Flag::Lowered
                && self.stream_cond_slice_holds(compiled, branch.conds, row, anc_count_queries)?
                    == Flag::Raised
            {
                group_ok = Flag::Raised;
            }
        }
        if seen_groups < compiled.group_count.0 || group_ok == Flag::Lowered {
            Ok(Flag::Lowered)
        } else {
            Ok(Flag::Raised)
        }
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
        let mut rows = sort_rows_preorder(rows, &self.bufs.binding_pool);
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
        let mut compiled = self.compile_stream_slots(clause, &rows, &clause.anc_count_queries);
        let mut write = 0_usize;
        for read in 0..rows.len() {
            let Some(&row) = rows.get(read) else {
                break;
            };
            self.step_stream_slots(&mut compiled, row, &clause.anc_count_queries);
            if self.stream_row_passes_filters(&compiled, row, &clause.anc_count_queries)?
                == Flag::Raised
            {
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
