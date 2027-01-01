//! Tree-backed per-row fact materialization and condition stepping helpers.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{BindingsView, BoundLookup, DirectFactEntry, EvalReject};
use super::super::types::{
    EvalCtx, FactEntry, FactRow, FactView, GroupWinResult, RowBindings, RowFacts, RowStep,
    RowWorkBufs,
};
use super::{EvaluatorStreamService, condition, extent, policy, window};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort as _;
use crate::direct_match::concepts::program_ir::schema::{
    AncCountQuery, DirectBoundNode, SlotAncCount,
};
use crate::direct_match::schema::{BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{ByteSpan, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchExtent, MatchValue};
use ryo_relations::table::types::Count;
use std::mem;
use std::rc::Rc;

/// High-water retain capacity for reusable per-file row evaluation buffers.
const ROW_SCRATCH_RETAIN_CAP: usize = 64;

/// Return whether `(slot, prop)` has already been materialized in `facts`.
#[inline]
pub(super) fn has_fact(facts: FactView<'_>, slot: Count, prop: SyntaxProperty) -> Flag {
    match facts {
        FactView::Direct(direct) => {
            for fact in direct {
                if fact.direct_slot == slot && fact.direct_prop == prop {
                    return Flag::Raised;
                }
            }
        }
        FactView::Shared(shared) => {
            for fact in shared {
                if fact.slot == slot && fact.prop == prop {
                    return Flag::Raised;
                }
            }
        }
        FactView::Appended { prefix, tail } => {
            if tail.slot == slot && tail.prop == prop {
                return Flag::Raised;
            }
            for fact in prefix {
                if fact.slot == slot && fact.prop == prop {
                    return Flag::Raised;
                }
            }
        }
    }
    Flag::Lowered
}

/// Return whether `(slot, prop)` has already been materialized in `direct_facts`.
#[inline]
fn has_direct_fact(facts: &[DirectFactEntry], slot: Count, prop: SyntaxProperty) -> Flag {
    for fact in facts {
        if fact.direct_slot == slot && fact.direct_prop == prop {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Return whether any precomputed group-window condition requires the physical line index.
fn wins_need_lines(wins: &[GroupWinResult<'_>]) -> Flag {
    for win in wins {
        let cond = match win {
            GroupWinResult::Int(win_val) => win_val.cond,
            GroupWinResult::Scalars { cond, .. } => cond,
        };
        if cond.meta.needs_lines == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Convert a condition evaluation outcome into `Flag`, surfacing `EvalReject::LibraryFault` loudly.
#[inline]
pub(super) const fn eval_result_to_flag(res: Result<(), EvalReject>) -> Result<Flag, WalkError> {
    match res {
        Ok(()) => Ok(Flag::Raised),
        Err(EvalReject::Undefined | EvalReject::Mismatch) => Ok(Flag::Lowered),
        Err(EvalReject::LibraryFault) => Err(WalkError::Library),
    }
}

impl<N> RowWorkBufs<'_, N>
where
    N: Copy,
{
    /// Share `empty_anc_counts` when `anc_counts` is empty, otherwise wrap `anc_counts` in `Rc`.
    #[inline]
    pub(super) fn wrap_anc_counts(&self, anc_counts: &[SlotAncCount]) -> Rc<[SlotAncCount]> {
        if anc_counts.is_empty() {
            Rc::clone(&self.empty_anc_counts)
        } else {
            Rc::from(anc_counts)
        }
    }

    /// Build a `FactRow` for a surviving simple-clause hit during Stage-1 extraction.
    pub(super) fn make_simple_extract_row(
        &mut self,
        bindings: &[BoundSlot<N>],
        anc_counts: &[SlotAncCount],
    ) -> FactRow<N> {
        let mut owned_bindings = Vec::with_capacity(bindings.len());
        owned_bindings.extend_from_slice(bindings);
        let facts: Vec<FactEntry> = self
            .direct_facts
            .drain(..)
            .map(|entry| FactEntry {
                slot: entry.direct_slot,
                prop: entry.direct_prop,
                val: Rc::new(entry.direct_val),
            })
            .collect();
        FactRow {
            bindings: RowBindings::Owned(owned_bindings),
            facts: RowFacts::Owned(facts),
            anc_counts: self.wrap_anc_counts(anc_counts),
        }
    }

    /// Populate `self.line_starts` lazily if projecting `extent` needs physical line offsets.
    #[inline]
    pub(super) fn populate_lines_for_extent(&mut self, extent_kind: MatchExtent) {
        if extent::extent_needs_lines(extent_kind) == Flag::Raised {
            extent::populate_lines(self.source, &mut self.line_starts);
        }
    }

    /// Populate `self.line_starts` lazily if projecting `extent` needs physical line offsets and return it.
    #[inline]
    pub(super) fn ensure_lines_for_extent(&mut self, extent_kind: MatchExtent) -> &[Count] {
        self.populate_lines_for_extent(extent_kind);
        &self.line_starts
    }

    /// Populate `self.line_starts` lazily if any precomputed window condition needs line offsets.
    pub(super) fn ensure_lines_for_wins(&mut self, wins: &[GroupWinResult<'_>]) {
        if wins_need_lines(wins) == Flag::Raised {
            extent::populate_lines(self.source, &mut self.line_starts);
        }
    }

    /// Reset `self.rows` and seed it from one flat-slab hit's binding and ancestor-count slices.
    pub(super) fn seed_hit(&mut self, bindings: &[BoundSlot<N>], anc_counts: &[SlotAncCount]) {
        self.rows.clear();
        if self.rows.capacity() > ROW_SCRATCH_RETAIN_CAP {
            self.rows.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
        let mut owned_bindings = Vec::with_capacity(bindings.len());
        owned_bindings.extend_from_slice(bindings);
        let shared_anc = self.wrap_anc_counts(anc_counts);
        self.rows.push(FactRow {
            bindings: RowBindings::Owned(owned_bindings),
            facts: RowFacts::Owned(Vec::new()),
            anc_counts: shared_anc,
        });
    }

    /// Prepare `self.next` and `self.work` for stepping one condition across `self.rows`.
    pub(super) fn begin_condition_step(&mut self) {
        self.next.clear();
        if self.next.capacity() > ROW_SCRATCH_RETAIN_CAP {
            self.next.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
        self.work.clear();
        if self.work.capacity() > ROW_SCRATCH_RETAIN_CAP {
            self.work.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
        self.work.extend(self.rows.drain(..).rev());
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

    /// Materialize `(slot, prop)` into `self.bufs.direct_facts` if absent.
    #[inline]
    fn load_direct_fact(
        &mut self,
        bindings: &[BoundSlot<T::Node>],
        slot: Count,
        prop: SyntaxProperty,
    ) -> Result<Flag, WalkError> {
        if has_direct_fact(&self.bufs.direct_facts, slot, prop) == Flag::Raised {
            return Ok(Flag::Raised);
        }
        let BoundLookup::Found(bound) =
            policy::find_bound_slot(BindingsView::Slice(bindings), slot)
        else {
            return Ok(Flag::Lowered);
        };
        let val = self.read_bound_fact(bound, prop)?;
        if matches!(val, SyntaxValue::Absent) {
            return Ok(Flag::Lowered);
        }
        self.bufs.direct_facts.push(DirectFactEntry {
            direct_slot: slot,
            direct_prop: prop,
            direct_val: val,
        });
        Ok(Flag::Raised)
    }

    /// Materialize `(slot, prop)` into `self.bufs.facts` if absent.
    #[inline]
    fn load_shared_fact(
        &mut self,
        bindings: BindingsView<'_, T::Node>,
        slot: Count,
        prop: SyntaxProperty,
    ) -> Result<Flag, WalkError> {
        if has_fact(self.bufs.facts.view(), slot, prop) == Flag::Raised {
            return Ok(Flag::Raised);
        }
        let BoundLookup::Found(bound) = policy::find_bound_slot(bindings, slot) else {
            return Ok(Flag::Lowered);
        };
        let val = self.read_bound_fact(bound, prop)?;
        if matches!(val, SyntaxValue::Absent) {
            return Ok(Flag::Lowered);
        }
        self.bufs.facts.push_entry(FactEntry {
            slot,
            prop,
            val: Rc::new(val),
        });
        Ok(Flag::Raised)
    }

    /// Evaluate one non-expanding condition against `bindings` using inline `direct_facts`.
    pub(super) fn eval_simple_direct(
        &mut self,
        cond: &'s CompiledCondition,
        bindings: &[BoundSlot<T::Node>],
        anc_counts: &[SlotAncCount],
        anc_count_queries: &[AncCountQuery],
    ) -> Result<Flag, WalkError> {
        for read in &cond.reads {
            if self.load_direct_fact(bindings, read.slot, read.property)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        let view = BindingsView::Slice(bindings);
        self.collect_ops_for_slots(&cond.meta.op_slots, view);
        self.collect_child_counts_for_cond(cond, view);
        let line_count = if cond.meta.needs_lines == Flag::Raised {
            extent::ensure_lines(self.bufs.source, &mut self.bufs.line_starts).len()
        } else {
            0_usize
        };
        let starts = if line_count > 0 {
            self.bufs.line_starts.as_slice()
        } else {
            &[][..]
        };
        let ctx = EvalCtx {
            bindings: view,
            source: self.bufs.source,
            file: self.bufs.file,
            line_starts: starts,
            facts: FactView::Direct(&self.bufs.direct_facts),
            ops: &self.bufs.eval.ops,
            anc_counts,
            anc_count_queries,
            child_counts: &self.bufs.eval.child_counts,
            window: Err(EvalReject::Undefined),
        };
        eval_result_to_flag(self.bufs.eval.cond_scratch.eval_cond(cond, &ctx))
    }

    /// Evaluate one non-expanding condition against `bindings` using `Rc`-shared `bufs.facts`.
    pub(super) fn eval_simple_shared(
        &mut self,
        cond: &'s CompiledCondition,
        bindings: BindingsView<'_, T::Node>,
        anc_counts: &[SlotAncCount],
        anc_count_queries: &[AncCountQuery],
    ) -> Result<Flag, WalkError> {
        for read in &cond.reads {
            if self.load_shared_fact(bindings, read.slot, read.property)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        self.collect_ops_for_slots(&cond.meta.op_slots, bindings);
        self.collect_child_counts_for_cond(cond, bindings);
        let line_count = if cond.meta.needs_lines == Flag::Raised {
            extent::ensure_lines(self.bufs.source, &mut self.bufs.line_starts).len()
        } else {
            0_usize
        };
        let starts = if line_count > 0 {
            self.bufs.line_starts.as_slice()
        } else {
            &[][..]
        };
        let ctx = EvalCtx {
            bindings,
            source: self.bufs.source,
            file: self.bufs.file,
            line_starts: starts,
            facts: self.bufs.facts.view(),
            ops: &self.bufs.eval.ops,
            anc_counts,
            anc_count_queries,
            child_counts: &self.bufs.eval.child_counts,
            window: Err(EvalReject::Undefined),
        };
        eval_result_to_flag(self.bufs.eval.cond_scratch.eval_cond(cond, &ctx))
    }

    /// Evaluate one disjunctive `or` group against `bindings` using inline `direct_facts`.
    fn eval_or_group_direct(
        &mut self,
        or_group: &'s CompiledOrGroup,
        bindings: &[BoundSlot<T::Node>],
        anc_counts: &[SlotAncCount],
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
            if self.eval_simple_direct(cond, bindings, anc_counts, anc_count_queries)?
                == Flag::Lowered
            {
                failed_branch = branch_idx;
            }
        }
        if cur_branch != usize::MAX && failed_branch != cur_branch {
            return Ok(Flag::Raised);
        }
        Ok(Flag::Lowered)
    }

    /// Evaluate one disjunctive `or` group against `bindings` using `Rc`-shared `bufs.facts`.
    fn eval_or_group_shared(
        &mut self,
        or_group: &'s CompiledOrGroup,
        bindings: BindingsView<'_, T::Node>,
        anc_counts: &[SlotAncCount],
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
            if self.eval_simple_shared(cond, bindings, anc_counts, anc_count_queries)?
                == Flag::Lowered
            {
                failed_branch = branch_idx;
            }
        }
        if cur_branch != usize::MAX && failed_branch != cur_branch {
            return Ok(Flag::Raised);
        }
        Ok(Flag::Lowered)
    }

    /// Evaluate all conditions and `or` groups of a simple non-expanding clause on one hit with zero `Rc` allocations.
    pub(super) fn eval_simple_clause(
        &mut self,
        clause: &'s CompiledClause,
        bindings: &[BoundSlot<T::Node>],
        anc_counts: &[SlotAncCount],
    ) -> Result<Flag, WalkError> {
        if !self.bufs.direct_facts.is_empty() {
            self.bufs.direct_facts.clear();
            if self.bufs.direct_facts.capacity() > ROW_SCRATCH_RETAIN_CAP {
                self.bufs.direct_facts.shrink_to(ROW_SCRATCH_RETAIN_CAP);
            }
        }
        for cond in &clause.conditions {
            if self.eval_simple_direct(cond, bindings, anc_counts, &clause.anc_count_queries)?
                == Flag::Lowered
            {
                return Ok(Flag::Lowered);
            }
        }
        for or_group in &clause.or_groups {
            if self.eval_or_group_direct(
                or_group,
                bindings,
                anc_counts,
                &clause.anc_count_queries,
            )? == Flag::Lowered
            {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    /// Advance one candidate `FactRow` through a single compiled condition, handling collections and flow paths.
    fn step_row(
        &mut self,
        cond: &'s CompiledCondition,
        anc_count_queries: &[AncCountQuery],
        mut row: FactRow<T::Node>,
    ) -> Result<RowStep<'s, T::Node>, WalkError> {
        for read in &cond.reads {
            if has_fact(row.facts.view(), read.slot, read.property) == Flag::Raised {
                continue;
            }
            let BoundLookup::Found(bound) = policy::find_bound_slot(row.bindings.view(), read.slot)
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
                    val: Rc::new(val),
                    span: ByteSpan {
                        start: bound.start,
                        end: bound.end,
                    },
                    query,
                });
            }
            if let SyntaxValue::Items(items) = &val
                && condition::is_collection_prop(read.property) == Flag::Raised
            {
                row.expand_collection_items(
                    read.slot,
                    read.property,
                    bound,
                    items,
                    &mut self.bufs.work,
                )?;
                return Ok(RowStep::Done);
            }
            row.facts.push_entry(FactEntry {
                slot: read.slot,
                prop: read.property,
                val: Rc::new(val),
            });
        }
        if matches!(cond.condition.right, MatchValue::Path(_))
            || cond.meta.has_window == Flag::Raised
        {
            return Ok(RowStep::Keep(row));
        }
        let view = row.bindings.view();
        self.collect_ops_for_slots(&cond.meta.op_slots, view);
        self.collect_child_counts_for_cond(cond, view);
        let line_count = if cond.meta.needs_lines == Flag::Raised {
            extent::ensure_lines(self.bufs.source, &mut self.bufs.line_starts).len()
        } else {
            0_usize
        };
        let starts = if line_count > 0 {
            self.bufs.line_starts.as_slice()
        } else {
            &[][..]
        };
        let ctx = EvalCtx {
            bindings: view,
            source: self.bufs.source,
            file: self.bufs.file,
            line_starts: starts,
            facts: row.facts.view(),
            ops: &self.bufs.eval.ops,
            anc_counts: &row.anc_counts,
            anc_count_queries,
            child_counts: &self.bufs.eval.child_counts,
            window: Err(EvalReject::Undefined),
        };
        if eval_result_to_flag(self.bufs.eval.cond_scratch.eval_cond(cond, &ctx))? == Flag::Raised {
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
        self.bufs.begin_condition_step();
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
                    row.push_path_rows(slot, property, &val, spans.0, &mut self.bufs.next);
                }
            }
        }
        mem::swap(&mut self.bufs.rows, &mut self.bufs.next);
        Ok(())
    }

    /// Preload lazy syntax facts needed by a file-stream `or` group for one `row`.
    fn preload_or_group_facts(
        &self,
        row: &mut FactRow<T::Node>,
        or_group: &CompiledOrGroup,
    ) -> Result<(), WalkError> {
        for read in or_group
            .0
            .iter()
            .flat_map(|branch| branch.iter())
            .flat_map(|cond| cond.reads.iter())
        {
            if has_fact(row.facts.view(), read.slot, read.property) == Flag::Raised {
                continue;
            }
            if let BoundLookup::Found(bound) =
                policy::find_bound_slot(row.bindings.view(), read.slot)
            {
                let val = self.read_bound_fact(bound, read.property)?;
                row.facts.push_entry(FactEntry {
                    slot: read.slot,
                    prop: read.property,
                    val: Rc::new(val),
                });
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
            mem::swap(&mut self.bufs.facts, &mut row.facts);
            let keep = self.eval_or_group_shared(
                or_group,
                row.bindings.view(),
                &row.anc_counts,
                anc_count_queries,
            );
            mem::swap(&mut self.bufs.facts, &mut row.facts);
            if keep? == Flag::Raised {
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
        self.bufs.seed_hit(bindings, anc_counts);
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
        wins: &[GroupWinResult<'s>],
        anc_count_queries: &[AncCountQuery],
        row: &FactRow<T::Node>,
    ) -> Result<Flag, WalkError> {
        for win in wins {
            let view = row.bindings.view();
            let matched = match win {
                GroupWinResult::Int(win_val) => {
                    self.collect_ops_for_slots(&win_val.cond.meta.op_slots, view);
                    self.collect_child_counts_for_cond(win_val.cond, view);
                    let ctx = EvalCtx {
                        bindings: view,
                        source: self.bufs.source,
                        file: self.bufs.file,
                        line_starts: &self.bufs.line_starts,
                        facts: row.facts.view(),
                        ops: &self.bufs.eval.ops,
                        anc_counts: &row.anc_counts,
                        anc_count_queries,
                        child_counts: &self.bufs.eval.child_counts,
                        window: win_val.value,
                    };
                    eval_result_to_flag(self.bufs.eval.cond_scratch.eval_cond(win_val.cond, &ctx))?
                }
                GroupWinResult::Scalars { cond, values } => {
                    self.collect_ops_for_slots(&cond.meta.op_slots, view);
                    self.collect_child_counts_for_cond(cond, view);
                    let ctx = EvalCtx {
                        bindings: view,
                        source: self.bufs.source,
                        file: self.bufs.file,
                        line_starts: &self.bufs.line_starts,
                        facts: row.facts.view(),
                        ops: &self.bufs.eval.ops,
                        anc_counts: &row.anc_counts,
                        anc_count_queries,
                        child_counts: &self.bufs.eval.child_counts,
                        window: Err(EvalReject::Undefined),
                    };
                    eval_result_to_flag(
                        self.bufs
                            .eval
                            .cond_scratch
                            .eval_cond_with_windows(cond, &ctx, values),
                    )?
                }
            };
            if matched == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }
}
