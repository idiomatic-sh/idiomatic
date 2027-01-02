//! Unified zero-`Rc` tree-backed per-row fact materialization, expansion, and condition stepping.

use super::super::constants::{EMPTY_STR, FACT_HEAD_EMPTY_RAW};
use super::super::interface::EvaluatorServicePort;
use super::super::schema::{
    BindingSlotPos, BoundLookup, DirectFactEntry, EvalReject, FactHead, IdxRange, PoolMark,
    SimpleClauseOutcome,
};
use super::super::types::{
    BindingSource, EvalCtx, FactPoolEntry, FactRow, FactView, GroupWinPlan, RowBindings, RowStep,
    RowWorkBufs, WinScalar,
};
use super::{EvaluatorStreamService, extent, policy, prop_eval, window};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort as _;
use crate::direct_match::concepts::program_ir::schema::{
    AncCountQuery, DirectBoundNode, SlotAncCount,
};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup, NodeIdentity,
};
use compact_str::CompactString;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{ByteSpan, Flag, KindBits, NameText, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchExtent, MatchValue};
use ryo_relations::table::types::Count;
use std::fmt::Write as _;
use std::mem;

/// High-water retain capacity for reusable per-file row and pool scratch buffers.
const ROW_SCRATCH_RETAIN_CAP: usize = 64;

/// Convert a condition evaluation outcome into `Flag`, surfacing `EvalReject::LibraryFault` loudly.
#[inline]
pub(super) const fn eval_result_to_flag(res: Result<(), EvalReject>) -> Result<Flag, WalkError> {
    match res {
        Ok(()) => Ok(Flag::Raised),
        Err(EvalReject::Undefined | EvalReject::Mismatch) => Ok(Flag::Lowered),
        Err(EvalReject::LibraryFault) => Err(WalkError::Library),
    }
}

/// Render one collection item's typed key into an inline-capable `CompactString`.
fn render_collection_item(
    property: SyntaxProperty,
    item: &SyntaxItem,
) -> Result<CompactString, WalkError> {
    let name: NameText<'static> = match (property, &item.key) {
        (SyntaxProperty::PatternReference, SyntaxItemKey::PatternReference(val)) => (*val).into(),
        (SyntaxProperty::PatternIssue, SyntaxItemKey::PatternIssue(val)) => (*val).into(),
        (SyntaxProperty::PatternSequence, SyntaxItemKey::PatternSequence(val)) => (*val).into(),
        (SyntaxProperty::PatternClass, SyntaxItemKey::PatternClass(val)) => (*val).into(),
        (
            SyntaxProperty::PatternCharacter,
            SyntaxItemKey::PatternCharacter { escape, code_point },
        ) => {
            let mut buf = CompactString::const_new(EMPTY_STR);
            buf.push_str(NameText::from(*escape).0.as_ref());
            if let CharacterEscape::Octal(digits) = escape {
                buf.push(' ');
                if write!(buf, "{digits}").is_err() {
                    // In-memory write is infallible.
                }
            }
            buf.push(' ');
            buf.push('U');
            buf.push('+');
            if write!(buf, "{code_point:04X}").is_err() {
                // In-memory write is infallible.
            }
            return Ok(buf);
        }
        (
            SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration,
            SyntaxItemKey::Text(text),
        ) => return Ok(text.as_ref().into()),
        _ => return Err(WalkError::Library),
    };
    Ok(name.0.into())
}

/// Compute the updated `BoundSlot` for one expanded collection item.
fn project_item_binding<N>(
    property: SyntaxProperty,
    parent_binding: BoundSlot<N>,
    mut updated: BoundSlot<N>,
    item: &SyntaxItem,
) -> Result<BoundSlot<N>, WalkError>
where
    N: Copy,
{
    if matches!(
        property,
        SyntaxProperty::BindingDeclaration | SyntaxProperty::BindingTarget
    ) {
        updated.start = item.span.start;
        updated.end = item.span.end;
        if property == SyntaxProperty::BindingDeclaration {
            updated.id = NodeIdentity {
                start: updated.start,
                end: updated.end,
                kind: KindBits(0),
            };
        }
        return Ok(updated);
    }
    updated.start = Offset(
        parent_binding
            .start
            .0
            .checked_add(item.span.start.0)
            .ok_or(WalkError::Library)?,
    );
    updated.end = Offset(
        parent_binding
            .start
            .0
            .checked_add(item.span.end.0)
            .ok_or(WalkError::Library)?,
    );
    if updated.start > updated.end || updated.end > parent_binding.end {
        return Err(WalkError::Library);
    }
    Ok(updated)
}

/// Apply a single-slot inline overlay onto a prepared `Pool` base.
#[inline]
pub(super) fn overlay_bindings<N>(
    base_bindings: RowBindings<N>,
    patch_idx: Count,
    patch: BoundSlot<N>,
) -> RowBindings<N>
where
    N: Copy,
{
    match base_bindings {
        RowBindings::Pool(base) | RowBindings::Overlay { base, .. } => RowBindings::Overlay {
            base,
            patch_idx,
            patch,
        },
    }
}

impl<N> RowWorkBufs<'_, N>
where
    N: Copy,
{
    /// Capture current flat pool lengths so non-deferred hits can rewind in O(1).
    #[inline]
    pub(super) const fn pool_mark(&self) -> PoolMark {
        PoolMark {
            facts: Count(self.fact_pool.len()),
            bindings: Count(self.binding_pool.len()),
            ancs: Count(self.anc_pool.len()),
        }
    }

    /// Rewind `fact_pool` to `mark`, capping oversized capacity.
    #[inline]
    pub(super) fn rewind_fact_pool(&mut self, mark: Count) {
        self.fact_pool.truncate(mark.0);
        if self.fact_pool.len() <= ROW_SCRATCH_RETAIN_CAP
            && self.fact_pool.capacity() > ROW_SCRATCH_RETAIN_CAP
        {
            self.fact_pool.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
    }

    /// Rewind all three flat pools to `mark`, capping oversized capacities.
    #[inline]
    pub(super) fn rewind_pools(&mut self, mark: PoolMark) {
        self.rewind_fact_pool(mark.facts);
        self.binding_pool.truncate(mark.bindings.0);
        if self.binding_pool.len() <= ROW_SCRATCH_RETAIN_CAP
            && self.binding_pool.capacity() > ROW_SCRATCH_RETAIN_CAP
        {
            self.binding_pool.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
        self.anc_pool.truncate(mark.ancs.0);
        if self.anc_pool.len() <= ROW_SCRATCH_RETAIN_CAP
            && self.anc_pool.capacity() > ROW_SCRATCH_RETAIN_CAP
        {
            self.anc_pool.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
    }

    /// Append one materialized syntax fact onto `fact_pool` linked to `prev`.
    #[inline]
    pub(super) fn push_fact(
        &mut self,
        prev: FactHead,
        slot: Count,
        prop: SyntaxProperty,
        val: SyntaxValue,
    ) -> Result<FactHead, WalkError> {
        let Ok(idx) = u32::try_from(self.fact_pool.len()) else {
            return Err(WalkError::Library);
        };
        if idx == FACT_HEAD_EMPTY_RAW {
            return Err(WalkError::Library);
        }
        self.fact_pool.push(FactPoolEntry {
            prev,
            entry: DirectFactEntry {
                direct_slot: slot,
                direct_prop: prop,
                direct_val: val,
            },
        });
        Ok(FactHead(idx))
    }

    /// Append a hit's binding and ancestor-count slices into flat pools and return a `FactRow`.
    #[inline]
    pub(super) fn push_row_slices(
        &mut self,
        bindings: &[BoundSlot<N>],
        anc_counts: &[SlotAncCount],
        facts: FactHead,
    ) -> FactRow<N> {
        let b_start = self.binding_pool.len();
        self.binding_pool.extend_from_slice(bindings);
        let b_range = IdxRange {
            start: Count(b_start),
            end: Count(self.binding_pool.len()),
        };
        let a_range = if anc_counts.is_empty() {
            IdxRange {
                start: Count(0),
                end: Count(0),
            }
        } else {
            let a_start = self.anc_pool.len();
            self.anc_pool.extend_from_slice(anc_counts);
            IdxRange {
                start: Count(a_start),
                end: Count(self.anc_pool.len()),
            }
        };
        FactRow {
            bindings: RowBindings::Pool(b_range),
            facts,
            anc_counts: a_range,
        }
    }

    /// Materialize an existing overlay into `binding_pool` only if a different slot is about to be overlaid.
    pub(super) fn prepare_overlay_base(
        &mut self,
        bindings: RowBindings<N>,
        target_pos: BindingSlotPos,
    ) -> RowBindings<N> {
        let RowBindings::Overlay {
            base,
            patch_idx,
            patch,
        } = bindings
        else {
            return bindings;
        };
        if matches!(target_pos, BindingSlotPos::At(pos) if pos == patch_idx) {
            return RowBindings::Pool(base);
        }
        let start = self.binding_pool.len();
        if base.start.0 <= base.end.0 && base.end.0 <= self.binding_pool.len() {
            self.binding_pool
                .extend_from_within(base.start.0..base.end.0);
        }
        if let Some(dst) = self.binding_pool.get_mut(start + patch_idx.0) {
            *dst = patch;
        }
        RowBindings::Pool(IdxRange {
            start: Count(start),
            end: Count(self.binding_pool.len()),
        })
    }

    /// Populate `self.line_starts` lazily if projecting `extent_kind` needs physical line offsets.
    #[inline]
    pub(super) fn populate_lines_for_extent(&mut self, extent_kind: MatchExtent) {
        if extent::extent_needs_lines(extent_kind) == Flag::Raised {
            extent::populate_lines(self.source, &mut self.line_starts);
        }
    }

    /// Expand one collection-valued syntax property into per-item rows inside `self.work` with zero `Rc`.
    pub(super) fn expand_collection_items(
        &mut self,
        row: FactRow<N>,
        slot: Count,
        property: SyntaxProperty,
        parent_binding: BoundSlot<N>,
        items: &[SyntaxItem],
    ) -> Result<(), WalkError> {
        if items.is_empty() {
            return Ok(());
        }
        let slot_pos = row.bindings.slot_pos(&self.binding_pool, slot);
        let base_entry = match slot_pos {
            BindingSlotPos::At(idx) => row.bindings.get_at(&self.binding_pool, idx),
            BindingSlotPos::Absent => BoundLookup::Absent,
        };
        let base_bindings = self.prepare_overlay_base(row.bindings, slot_pos);
        self.work.reserve(items.len());
        for item in items.iter().rev() {
            let rendered = render_collection_item(property, item)?;
            let bindings = match (slot_pos, base_entry) {
                (BindingSlotPos::At(patch_idx), BoundLookup::Found(entry)) => {
                    let patch = project_item_binding(property, parent_binding, entry, item)?;
                    overlay_bindings(base_bindings, patch_idx, patch)
                }
                _ => base_bindings,
            };
            let facts = self.push_fact(row.facts, slot, property, SyntaxValue::Text(rendered))?;
            self.work.push(FactRow {
                bindings,
                facts,
                anc_counts: row.anc_counts,
            });
        }
        Ok(())
    }

    /// Materialize one candidate row per flow-path witness span into `self.next` with zero `Rc`.
    pub(super) fn push_path_rows(
        &mut self,
        row: FactRow<N>,
        slot: Count,
        property: SyntaxProperty,
        val: SyntaxValue,
        spans: &[ByteSpan],
    ) -> Result<(), WalkError> {
        if spans.is_empty() {
            return Ok(());
        }
        let slot_pos = row.bindings.slot_pos(&self.binding_pool, slot);
        let base_entry = match slot_pos {
            BindingSlotPos::At(idx) => row.bindings.get_at(&self.binding_pool, idx),
            BindingSlotPos::Absent => BoundLookup::Absent,
        };
        let base_bindings = self.prepare_overlay_base(row.bindings, slot_pos);
        let facts = self.push_fact(row.facts, slot, property, val)?;
        self.next.reserve(spans.len());
        for &span in spans {
            let bindings = match (slot_pos, base_entry) {
                (BindingSlotPos::At(patch_idx), BoundLookup::Found(mut patch)) => {
                    patch.start = span.start;
                    patch.end = span.end;
                    overlay_bindings(base_bindings, patch_idx, patch)
                }
                _ => base_bindings,
            };
            self.next.push(FactRow {
                bindings,
                facts,
                anc_counts: row.anc_counts,
            });
        }
        Ok(())
    }
}

impl<'s, Owner, T, H> EvaluatorStreamService<'s, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Read one lazy syntax property from `self.tree` for the bound node or token in `bound`.
    #[inline]
    pub(super) fn read_bound_fact(
        &self,
        bound: BoundSlot<T::Node>,
        prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        match bound.node {
            DirectBoundNode::Node(node) => self.tree.fact(node, prop),
            DirectBoundNode::Token { owner, token } => self.tree.token_fact(owner, token, prop),
            DirectBoundNode::Leaf => Ok(SyntaxValue::Absent),
        }
    }

    /// Evaluate one condition whose lazy facts are already loaded, with optional precomputed `win_vals`.
    #[inline]
    pub(super) fn eval_prepared_cond(
        &mut self,
        cond: &'s CompiledCondition,
        source: BindingSource<'_, T::Node>,
        facts: FactHead,
        anc_count_queries: &[AncCountQuery],
        win_vals: &[Result<WinScalar, EvalReject>],
    ) -> Result<Flag, WalkError> {
        self.collect_ops_for_slots(&cond.meta.op_slots, source);
        self.collect_child_counts_for_cond(cond, source);
        if cond.meta.needs_lines == Flag::Raised {
            extent::populate_lines(self.bufs.source, &mut self.bufs.line_starts);
        }
        let starts = if cond.meta.needs_lines == Flag::Raised {
            self.bufs.line_starts.as_slice()
        } else {
            &[][..]
        };
        let ctx = EvalCtx {
            bindings: source.bindings_view(&self.bufs.binding_pool),
            source: self.bufs.source,
            file: self.bufs.file,
            line_starts: starts,
            facts: FactView::Pool {
                pool: &self.bufs.fact_pool,
                head: facts,
            },
            ops: &self.bufs.eval.ops,
            anc_counts: source.anc_slice(&self.bufs.anc_pool),
            anc_count_queries,
            child_counts: &self.bufs.eval.child_counts,
            window: Err(EvalReject::Undefined),
        };
        eval_result_to_flag(
            self.bufs
                .eval
                .cond_scratch
                .eval_cond_with_windows(cond, &ctx, win_vals),
        )
    }

    /// Evaluate one scalar `MatchValue` expression on `row` into a shared owned `WinScalar`.
    pub(super) fn eval_row_scalar(
        &mut self,
        expr: &'s MatchValue,
        row: FactRow<T::Node>,
        anc_count_queries: &[AncCountQuery],
        expr_regexes: &[CompiledRegex],
        rx_cursor: &mut Count,
    ) -> Result<WinScalar, EvalReject> {
        self.collect_ops_for_expr(expr, row.bindings);
        self.collect_child_counts_for_expr(expr, row.bindings);
        if prop_eval::needs_line_index(expr) == Flag::Raised {
            extent::populate_lines(self.bufs.source, &mut self.bufs.line_starts);
        }
        let ctx = EvalCtx {
            bindings: row.bindings.view(&self.bufs.binding_pool),
            source: self.bufs.source,
            file: self.bufs.file,
            line_starts: &self.bufs.line_starts,
            facts: FactView::Pool {
                pool: &self.bufs.fact_pool,
                head: row.facts,
            },
            ops: &self.bufs.eval.ops,
            anc_counts: policy::pool_slice(&self.bufs.anc_pool, row.anc_counts),
            anc_count_queries,
            child_counts: &self.bufs.eval.child_counts,
            window: Err(EvalReject::Undefined),
        };
        self.bufs
            .eval
            .cond_scratch
            .eval_scalar_owned(expr, &ctx, expr_regexes, rx_cursor)
    }

    /// Evaluate one non-expanding condition against `source` using unified zero-`Rc` `fact_pool`.
    pub(super) fn eval_simple_cond(
        &mut self,
        cond: &'s CompiledCondition,
        source: BindingSource<'_, T::Node>,
        facts_head: &mut FactHead,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<Flag, WalkError> {
        for read in &cond.reads {
            let fact_view = FactView::Pool {
                pool: &self.bufs.fact_pool,
                head: *facts_head,
            };
            if fact_view.has(read.slot, read.property) == Flag::Raised {
                continue;
            }
            let BoundLookup::Found(bound) =
                policy::find_bound_slot(source.bindings_view(&self.bufs.binding_pool), read.slot)
            else {
                return Ok(Flag::Lowered);
            };
            let val = self.read_bound_fact(bound, read.property)?;
            if matches!(val, SyntaxValue::Absent) {
                return Ok(Flag::Lowered);
            }
            *facts_head = self
                .bufs
                .push_fact(*facts_head, read.slot, read.property, val)?;
        }
        self.eval_prepared_cond(cond, source, *facts_head, anc_count_queries, &[])
    }

    /// Evaluate one disjunctive `or` group against `source` using unified zero-`Rc` `fact_pool`.
    pub(super) fn eval_or_group(
        &mut self,
        or_group: &'s CompiledOrGroup,
        source: BindingSource<'_, T::Node>,
        facts_head: &mut FactHead,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<Flag, WalkError> {
        for branch in &or_group.0 {
            if branch.is_empty() {
                return Ok(Flag::Raised);
            }
        }
        let mut cur_branch = usize::MAX;
        let mut failed_branch = usize::MAX;
        for (branch_idx, cond) in or_group
            .0
            .iter()
            .enumerate()
            .flat_map(|(bi, branch)| branch.iter().map(move |cond| (bi, cond)))
        {
            if cur_branch != usize::MAX && branch_idx != cur_branch && failed_branch != cur_branch {
                return Ok(Flag::Raised);
            }
            cur_branch = branch_idx;
            if failed_branch == branch_idx {
                continue;
            }
            if self.eval_simple_cond(cond, source, facts_head, anc_count_queries)? == Flag::Lowered
            {
                failed_branch = branch_idx;
            }
        }
        if cur_branch != usize::MAX && failed_branch != cur_branch {
            Ok(Flag::Raised)
        } else {
            Ok(Flag::Lowered)
        }
    }

    /// Evaluate all conditions and `or` groups of a simple non-expanding clause with zero `Rc` allocations.
    pub(super) fn eval_simple_clause(
        &mut self,
        clause: &'s CompiledClause,
        bindings: &[BoundSlot<T::Node>],
        anc_counts: &[SlotAncCount],
    ) -> Result<SimpleClauseOutcome, WalkError> {
        let mut head = FactHead(FACT_HEAD_EMPTY_RAW);
        let source = BindingSource::Direct {
            bindings,
            anc_counts,
        };
        for cond in &clause.conditions {
            if self.eval_simple_cond(cond, source, &mut head, &clause.anc_count_queries)?
                == Flag::Lowered
            {
                return Ok(SimpleClauseOutcome::Reject);
            }
        }
        for or_group in &clause.or_groups {
            if self.eval_or_group(or_group, source, &mut head, &clause.anc_count_queries)?
                == Flag::Lowered
            {
                return Ok(SimpleClauseOutcome::Reject);
            }
        }
        Ok(SimpleClauseOutcome::Accept(head))
    }

    /// Advance one candidate `FactRow` through a single compiled condition, handling collections and flow paths.
    fn step_row(
        &mut self,
        cond: &'s CompiledCondition,
        anc_count_queries: &[AncCountQuery],
        mut row: FactRow<T::Node>,
    ) -> Result<RowStep<'s, T::Node>, WalkError> {
        for read in &cond.reads {
            let fact_view = FactView::Pool {
                pool: &self.bufs.fact_pool,
                head: row.facts,
            };
            if fact_view.has(read.slot, read.property) == Flag::Raised {
                continue;
            }
            let BoundLookup::Found(bound) =
                policy::find_bound_slot(row.bindings.view(&self.bufs.binding_pool), read.slot)
            else {
                return Ok(RowStep::Done);
            };
            let val = self.read_bound_fact(bound, read.property)?;
            if let MatchValue::Path(query) = &cond.condition.right {
                if !matches!(val, SyntaxValue::Number(_)) {
                    return Ok(RowStep::Done);
                }
                let DirectBoundNode::Node(entry_node) = bound.node else {
                    return Ok(RowStep::Done);
                };
                return Ok(RowStep::PathQuery {
                    row,
                    slot: read.slot,
                    property: read.property,
                    entry_node,
                    val,
                    span: ByteSpan {
                        start: bound.start,
                        end: bound.end,
                    },
                    query,
                });
            }
            if let SyntaxValue::Items(items) = &val
                && prop_eval::is_collection_prop(read.property) == Flag::Raised
            {
                self.bufs
                    .expand_collection_items(row, read.slot, read.property, bound, items)?;
                return Ok(RowStep::Done);
            }
            row.facts = self
                .bufs
                .push_fact(row.facts, read.slot, read.property, val)?;
        }
        if matches!(cond.condition.right, MatchValue::Path(_))
            || cond.meta.has_window == Flag::Raised
        {
            return Ok(RowStep::Keep(row));
        }
        let source = BindingSource::Pooled {
            bindings: row.bindings,
            anc_counts: row.anc_counts,
        };
        if self.eval_prepared_cond(cond, source, row.facts, anc_count_queries, &[])? == Flag::Raised
        {
            Ok(RowStep::Keep(row))
        } else {
            Ok(RowStep::Done)
        }
    }

    /// Advance all rows in `self.bufs.rows` across one condition `cond`, collecting survivors in `self.bufs.rows`.
    fn step_condition_rows(
        &mut self,
        clause: &'s CompiledClause,
        cond: &'s CompiledCondition,
    ) -> Result<(), WalkError> {
        self.bufs.next.clear();
        if self.bufs.next.capacity() > ROW_SCRATCH_RETAIN_CAP {
            self.bufs.next.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
        self.bufs.work.clear();
        if self.bufs.work.capacity() > ROW_SCRATCH_RETAIN_CAP {
            self.bufs.work.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
        self.bufs.work.extend(self.bufs.rows.drain(..).rev());
        while let Some(row) = self.bufs.work.pop() {
            match self.step_row(cond, &clause.anc_count_queries, row)? {
                RowStep::Done => {}
                RowStep::Keep(ready) => self.bufs.next.push(ready),
                RowStep::PathQuery {
                    row,
                    slot,
                    property,
                    entry_node,
                    val,
                    span,
                    query,
                } => {
                    let region = self.tree.flow_region(entry_node)?;
                    let spans =
                        self.eval_reachability()
                            .paths(&region.graph, region.entry, query, span)?;
                    self.bufs
                        .push_path_rows(row, slot, property, val, &spans.0)?;
                }
            }
        }
        mem::swap(&mut self.bufs.rows, &mut self.bufs.next);
        Ok(())
    }

    /// Preload lazy syntax facts needed by a file-stream `or` group for one `row`.
    fn preload_or_group_facts(
        &mut self,
        row: &mut FactRow<T::Node>,
        or_group: &CompiledOrGroup,
    ) -> Result<(), WalkError> {
        for read in or_group
            .0
            .iter()
            .flat_map(|branch| branch.iter())
            .flat_map(|cond| cond.reads.iter())
        {
            let fact_view = FactView::Pool {
                pool: &self.bufs.fact_pool,
                head: row.facts,
            };
            if fact_view.has(read.slot, read.property) == Flag::Raised {
                continue;
            }
            if let BoundLookup::Found(bound) =
                policy::find_bound_slot(row.bindings.view(&self.bufs.binding_pool), read.slot)
            {
                let val = self.read_bound_fact(bound, read.property)?;
                row.facts = self
                    .bufs
                    .push_fact(row.facts, read.slot, read.property, val)?;
            }
        }
        Ok(())
    }

    /// Apply one `or_group` to `self.bufs.rows`, preloading facts for stream groups or filtering in place.
    fn apply_or_group(
        &mut self,
        or_group: &'s CompiledOrGroup,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<(), WalkError> {
        if window::or_group_has_file_stream(or_group) == Flag::Raised {
            let mut active = mem::take(&mut self.bufs.rows);
            for row in &mut active {
                self.preload_or_group_facts(row, or_group)?;
            }
            self.bufs.rows = active;
            return Ok(());
        }
        self.bufs.next.clear();
        if self.bufs.next.capacity() > ROW_SCRATCH_RETAIN_CAP {
            self.bufs.next.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
        let mut active = mem::take(&mut self.bufs.rows);
        for mut row in active.drain(..) {
            let source = BindingSource::Pooled {
                bindings: row.bindings,
                anc_counts: row.anc_counts,
            };
            if self.eval_or_group(or_group, source, &mut row.facts, anc_count_queries)?
                == Flag::Raised
            {
                self.bufs.next.push(row);
            }
        }
        self.bufs.rows = mem::take(&mut self.bufs.next);
        self.bufs.next = active;
        Ok(())
    }

    /// Run all conditions and `or` groups of `clause` on one hit's slices, populating `self.bufs.rows`.
    pub(super) fn expand_clause_rows(
        &mut self,
        clause: &'s CompiledClause,
        bindings: &[BoundSlot<T::Node>],
        anc_counts: &[SlotAncCount],
    ) -> Result<(), WalkError> {
        self.bufs.rows.clear();
        if self.bufs.rows.capacity() > ROW_SCRATCH_RETAIN_CAP {
            self.bufs.rows.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
        let seed = self
            .bufs
            .push_row_slices(bindings, anc_counts, FactHead(FACT_HEAD_EMPTY_RAW));
        self.bufs.rows.push(seed);
        for cond in &clause.conditions {
            if self.bufs.rows.is_empty() {
                break;
            }
            self.step_condition_rows(clause, cond)?;
        }
        for or_group in &clause.or_groups {
            if self.bufs.rows.is_empty() {
                break;
            }
            self.apply_or_group(or_group, &clause.anc_count_queries)?;
        }
        Ok(())
    }

    /// Evaluate all precomputed group-window conditions against one grouped `row`.
    pub(super) fn eval_window_row(
        &mut self,
        plan: &GroupWinPlan<'s>,
        anc_count_queries: &[AncCountQuery],
        row: FactRow<T::Node>,
    ) -> Result<Flag, WalkError> {
        let source = BindingSource::Pooled {
            bindings: row.bindings,
            anc_counts: row.anc_counts,
        };
        for &entry in &plan.conds {
            let slice = match plan.values.get(entry.range.start.0..entry.range.end.0) {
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
}
