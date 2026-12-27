//! Tree-backed per-row fact materialization and condition stepping helpers.

use super::super::types::{
    DirectFactEntry, EvalCtx, EvalReject, FactEntry, FactRow, FactView, OutState,
};
use super::window::GroupWinResult;
use super::window_eval::StreamEvalScratch;
use super::{condition, extent, scalars, window};
use crate::direct_match::schema::internal::{AncCountQuery, DirectBoundNode, SlotAncCount};
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup, FileContext, SourceBytes,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{ByteSpan, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{BoundPathQuery, MatchExtent, MatchValue};
use ryo_table::table::types::Count;
use std::mem;
use std::rc::Rc;

/// High-water retain capacity for reusable per-file row evaluation buffers.
const ROW_SCRATCH_RETAIN_CAP: usize = 64;

/// Outcome of advancing one condition row before flow-path queries.
pub(super) enum RowStep<'c, N> {
    /// Row satisfied the condition (or deferred to a window pass) and remains active.
    Keep(FactRow<N>),
    /// Row requires a control-flow reachability query before continuing.
    PathQuery {
        /// Active row awaiting flow-path witness expansion.
        row: FactRow<N>,
        /// Capture slot receiving the witness span.
        slot: Count,
        /// Property key recorded in `row.facts`.
        property: SyntaxProperty,
        /// Syntax node anchoring the flow region.
        entry_node: N,
        /// Shared materialized entry fact value.
        val: Rc<SyntaxValue>,
        /// Owner byte span of the bound slot.
        span: ByteSpan,
        /// Path reachability query to evaluate.
        query: &'c BoundPathQuery,
    },
    /// Row failed the condition or expanded into `work` and needs no further handling here.
    Done,
}

/// Outcome of looking up one capture slot inside a `BoundSlot` slice.
#[derive(Clone, Copy)]
pub(super) enum BoundLookup<N> {
    /// Capture slot was not bound on this row.
    Absent,
    /// Bound capture slot entry.
    Found(BoundSlot<N>),
}

/// Look up `slot` inside `bindings` in O(1) when slots are dense-indexed, scanning remaining slots otherwise.
#[inline]
pub(super) fn find_bound<N>(bindings: &[BoundSlot<N>], slot: Count) -> BoundLookup<N>
where
    N: Copy,
{
    if let Some(&bound) = bindings.get(slot.0)
        && bound.slot == slot
    {
        return BoundLookup::Found(bound);
    }
    for &bound in bindings {
        if bound.slot == slot {
            return BoundLookup::Found(bound);
        }
    }
    BoundLookup::Absent
}

/// Return whether `(slot, prop)` has already been materialized in `facts`.
#[inline]
pub(super) fn has_fact(facts: &[FactEntry], slot: Count, prop: SyntaxProperty) -> Flag {
    for fact in facts {
        if fact.slot == slot && fact.prop == prop {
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

/// Read one lazy syntax property from `tree` for the bound node or token in `bound`.
#[inline]
fn read_fact<T>(
    tree: &T,
    bound: BoundSlot<T::Node>,
    prop: SyntaxProperty,
) -> Result<SyntaxValue, WalkError>
where
    T: SyntaxTreeServicePort,
{
    match bound.node {
        DirectBoundNode::Node(node) => tree.fact(node, prop),
        DirectBoundNode::Token { owner, token } => tree.token_fact(owner, token, prop),
        DirectBoundNode::Leaf => Ok(SyntaxValue::Absent),
    }
}

/// Static fact-storage policy avoiding runtime mode flags between direct inline and `Rc`-shared rows.
trait FactStorePolicy {
    /// Materialize `(slot, prop)` into this policy's store if absent; returns `Flag::Lowered` on miss/absent.
    fn load_fact<T>(
        bufs: &mut RowWorkBufs<'_, T::Node>,
        tree: &T,
        bindings: &[BoundSlot<T::Node>],
        slot: Count,
        prop: SyntaxProperty,
    ) -> Result<Flag, WalkError>
    where
        T: SyntaxTreeServicePort;
    /// Borrow the policy's store as a `FactView`.
    fn view<'b>(direct_facts: &'b [DirectFactEntry], shared_facts: &'b [FactEntry])
    -> FactView<'b>;
}

/// Zero-`Rc` inline fact store for simple single-row clauses.
struct DirectFactPolicy;
impl FactStorePolicy for DirectFactPolicy {
    #[inline]
    fn load_fact<T>(
        bufs: &mut RowWorkBufs<'_, T::Node>,
        tree: &T,
        bindings: &[BoundSlot<T::Node>],
        slot: Count,
        prop: SyntaxProperty,
    ) -> Result<Flag, WalkError>
    where
        T: SyntaxTreeServicePort,
    {
        if bufs
            .direct_facts
            .iter()
            .any(|entry| entry.slot == slot && entry.prop == prop)
        {
            return Ok(Flag::Raised);
        }
        let BoundLookup::Found(bound) = find_bound(bindings, slot) else {
            return Ok(Flag::Lowered);
        };
        let val = read_fact(tree, bound, prop)?;
        if matches!(val, SyntaxValue::Absent) {
            return Ok(Flag::Lowered);
        }
        bufs.direct_facts.push(DirectFactEntry { slot, prop, val });
        Ok(Flag::Raised)
    }

    #[inline]
    fn view<'b>(
        direct_facts: &'b [DirectFactEntry],
        _shared_facts: &'b [FactEntry],
    ) -> FactView<'b> {
        FactView::Direct(direct_facts)
    }
}

/// `Rc`-shared fact store for collection-expanded multi-row clauses.
struct SharedFactPolicy;
impl FactStorePolicy for SharedFactPolicy {
    #[inline]
    fn load_fact<T>(
        bufs: &mut RowWorkBufs<'_, T::Node>,
        tree: &T,
        bindings: &[BoundSlot<T::Node>],
        slot: Count,
        prop: SyntaxProperty,
    ) -> Result<Flag, WalkError>
    where
        T: SyntaxTreeServicePort,
    {
        if has_fact(&bufs.facts, slot, prop) == Flag::Raised {
            return Ok(Flag::Raised);
        }
        let BoundLookup::Found(bound) = find_bound(bindings, slot) else {
            return Ok(Flag::Lowered);
        };
        let val = read_fact(tree, bound, prop)?;
        if matches!(val, SyntaxValue::Absent) {
            return Ok(Flag::Lowered);
        }
        bufs.facts.push(FactEntry {
            slot,
            prop,
            val: Rc::new(val),
        });
        Ok(Flag::Raised)
    }

    #[inline]
    fn view<'b>(
        _direct_facts: &'b [DirectFactEntry],
        shared_facts: &'b [FactEntry],
    ) -> FactView<'b> {
        FactView::Shared(shared_facts)
    }
}

/// Reusable per-file evaluation state bundling row scratch buffers, line index, and expression scratch.
pub(super) struct RowWorkBufs<'a, N> {
    /// File path and attribute metadata.
    pub(super) file: FileContext<'a>,
    /// Raw file source bytes.
    pub(super) source: SourceBytes<'a>,
    /// Lazily populated physical line-start byte offsets.
    pub(super) line_starts: Vec<Count>,
    /// Active rows surviving the current condition step.
    pub(super) rows: Vec<FactRow<N>>,
    /// Next-step staging buffer swapped with `rows`.
    pub(super) next: Vec<FactRow<N>>,
    /// Stack of rows expanded by collection properties during one condition step.
    pub(super) work: Vec<FactRow<N>>,
    /// Reusable per-row materialized facts buffer for expanded `or`-group evaluation.
    pub(super) facts: Vec<FactEntry>,
    /// Reusable zero-`Rc` inline facts buffer for simple clauses (zero heap `Rc` allocations per hit).
    pub(super) direct_facts: Vec<DirectFactEntry>,
    /// Shared empty `anc_counts` slice eliminating per-hit `Rc::from(vec![])` allocations.
    pub(super) empty_anc_counts: Rc<[SlotAncCount]>,
    /// Reusable operator-span and child-count evaluation scratch buffers.
    pub(super) eval: StreamEvalScratch<'a, N>,
}

impl<'a, N> RowWorkBufs<'a, N>
where
    N: Copy,
{
    /// Allocate empty reusable scratch buffers for one file evaluation pass.
    pub(super) fn new(file: FileContext<'a>, source: SourceBytes<'a>) -> Self {
        Self {
            file,
            source,
            line_starts: Vec::new(),
            rows: Vec::new(),
            next: Vec::new(),
            work: Vec::new(),
            facts: Vec::new(),
            direct_facts: Vec::new(),
            empty_anc_counts: Rc::from([]),
            eval: StreamEvalScratch::new(),
        }
    }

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
        FactRow {
            bindings: owned_bindings,
            facts: self.drain_direct_facts_shared(),
            anc_counts: self.wrap_anc_counts(anc_counts),
        }
    }

    /// Convert materialized `direct_facts` into `Rc`-backed `FactEntry`s only when extracting a surviving row.
    pub(super) fn drain_direct_facts_shared(&mut self) -> Vec<FactEntry> {
        let mut out = Vec::with_capacity(self.direct_facts.len());
        for entry in self.direct_facts.drain(..) {
            out.push(FactEntry {
                slot: entry.slot,
                prop: entry.prop,
                val: Rc::new(entry.val),
            });
        }
        out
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
            bindings: owned_bindings,
            facts: Vec::new(),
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

    /// Record exclusion entries for every expanded surviving row in `self.rows`.
    pub(super) fn record_excluded_rows<F>(
        &mut self,
        clause: &CompiledClause,
        out: &mut OutState<N, F>,
    ) {
        if extent::extent_needs_lines(clause.extent) == Flag::Raised {
            extent::populate_lines(self.source, &mut self.line_starts);
        }
        for row in self.rows.drain(..) {
            extent::record_excluded(clause, &row.bindings, self.source, &self.line_starts, out);
        }
    }

    /// Evaluate one non-expanding condition against `bindings` under static fact policy `P`.
    fn eval_simple_with<T, P>(
        &mut self,
        tree: &T,
        cond: &'a CompiledCondition,
        bindings: &[BoundSlot<N>],
        anc_counts: &[SlotAncCount],
        anc_count_queries: &[AncCountQuery],
    ) -> Result<Flag, WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
        P: FactStorePolicy,
    {
        for read in &cond.reads {
            if P::load_fact(self, tree, bindings, read.slot, read.property)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        self.eval
            .collect_ops_for_slots(tree, &cond.meta.op_slots, bindings);
        self.eval
            .collect_child_counts_for_cond(tree, cond, bindings);
        let line_count = if cond.meta.needs_lines == Flag::Raised {
            extent::ensure_lines(self.source, &mut self.line_starts).len()
        } else {
            0_usize
        };
        let starts = if line_count > 0 {
            self.line_starts.as_slice()
        } else {
            &[][..]
        };
        let ctx = EvalCtx {
            bindings,
            source: self.source,
            file: self.file,
            line_starts: starts,
            facts: P::view(&self.direct_facts, &self.facts),
            ops: &self.eval.ops,
            anc_counts,
            anc_count_queries,
            child_counts: &self.eval.child_counts,
            window: Err(EvalReject::Undefined),
        };
        eval_result_to_flag(condition::eval_cond(
            cond,
            &ctx,
            &mut self.eval.cond_scratch,
        ))
    }

    /// Evaluate one disjunctive `or` group against `bindings` under static policy `P` without nested loops.
    fn eval_or_group_with<T, P>(
        &mut self,
        tree: &T,
        or_group: &'a CompiledOrGroup,
        bindings: &[BoundSlot<N>],
        anc_counts: &[SlotAncCount],
        anc_count_queries: &[AncCountQuery],
    ) -> Result<Flag, WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
        P: FactStorePolicy,
    {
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
            if self.eval_simple_with::<T, P>(tree, cond, bindings, anc_counts, anc_count_queries)?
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
    pub(super) fn eval_simple_clause<T>(
        &mut self,
        tree: &T,
        clause: &'a CompiledClause,
        bindings: &[BoundSlot<N>],
        anc_counts: &[SlotAncCount],
    ) -> Result<Flag, WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
    {
        if !self.direct_facts.is_empty() {
            self.direct_facts.clear();
            if self.direct_facts.capacity() > ROW_SCRATCH_RETAIN_CAP {
                self.direct_facts.shrink_to(ROW_SCRATCH_RETAIN_CAP);
            }
        }
        for cond in &clause.conditions {
            if self.eval_simple_with::<T, DirectFactPolicy>(
                tree,
                cond,
                bindings,
                anc_counts,
                &clause.anc_count_queries,
            )? == Flag::Lowered
            {
                return Ok(Flag::Lowered);
            }
        }
        for or_group in &clause.or_groups {
            if self.eval_or_group_with::<T, DirectFactPolicy>(
                tree,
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
    pub(super) fn step_row<T>(
        &mut self,
        tree: &T,
        cond: &'a CompiledCondition,
        anc_count_queries: &[AncCountQuery],
        mut row: FactRow<N>,
    ) -> Result<RowStep<'a, N>, WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
    {
        for read in &cond.reads {
            if has_fact(&row.facts, read.slot, read.property) == Flag::Raised {
                continue;
            }
            let BoundLookup::Found(bound) = find_bound(&row.bindings, read.slot) else {
                return Ok(RowStep::Done);
            };
            let val = read_fact(tree, bound, read.property)?;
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
                scalars::expand_collection_items(
                    &row,
                    read.slot,
                    read.property,
                    bound,
                    items,
                    &mut self.work,
                )?;
                return Ok(RowStep::Done);
            }
            row.facts.push(FactEntry {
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
        self.eval
            .collect_ops_for_slots(tree, &cond.meta.op_slots, &row.bindings);
        self.eval
            .collect_child_counts_for_cond(tree, cond, &row.bindings);
        let line_count = if cond.meta.needs_lines == Flag::Raised {
            extent::ensure_lines(self.source, &mut self.line_starts).len()
        } else {
            0_usize
        };
        let starts = if line_count > 0 {
            self.line_starts.as_slice()
        } else {
            &[][..]
        };
        let ctx = EvalCtx {
            bindings: &row.bindings,
            source: self.source,
            file: self.file,
            line_starts: starts,
            facts: FactView::Shared(&row.facts),
            ops: &self.eval.ops,
            anc_counts: &row.anc_counts,
            anc_count_queries,
            child_counts: &self.eval.child_counts,
            window: Err(EvalReject::Undefined),
        };
        if eval_result_to_flag(condition::eval_cond(
            cond,
            &ctx,
            &mut self.eval.cond_scratch,
        ))? == Flag::Raised
        {
            Ok(RowStep::Keep(row))
        } else {
            Ok(RowStep::Done)
        }
    }

    /// Populate `self.line_starts` lazily if any precomputed window condition needs line offsets.
    pub(super) fn ensure_lines_for_wins(&mut self, wins: &[GroupWinResult<'_>]) {
        if wins_need_lines(wins) == Flag::Raised {
            extent::populate_lines(self.source, &mut self.line_starts);
        }
    }

    /// Evaluate all precomputed group-window conditions against one grouped `row`.
    pub(super) fn eval_window_row<T>(
        &mut self,
        tree: &T,
        wins: &[GroupWinResult<'a>],
        anc_count_queries: &[AncCountQuery],
        row: &FactRow<N>,
    ) -> Result<Flag, WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
    {
        for win in wins {
            let matched = match win {
                GroupWinResult::Int(win_val) => {
                    self.eval.collect_ops_for_slots(
                        tree,
                        &win_val.cond.meta.op_slots,
                        &row.bindings,
                    );
                    self.eval
                        .collect_child_counts_for_cond(tree, win_val.cond, &row.bindings);
                    let ctx = EvalCtx {
                        bindings: &row.bindings,
                        source: self.source,
                        file: self.file,
                        line_starts: &self.line_starts,
                        facts: FactView::Shared(&row.facts),
                        ops: &self.eval.ops,
                        anc_counts: &row.anc_counts,
                        anc_count_queries,
                        child_counts: &self.eval.child_counts,
                        window: win_val.value,
                    };
                    eval_result_to_flag(condition::eval_cond(
                        win_val.cond,
                        &ctx,
                        &mut self.eval.cond_scratch,
                    ))?
                }
                GroupWinResult::Scalars { cond, values } => {
                    self.eval
                        .collect_ops_for_slots(tree, &cond.meta.op_slots, &row.bindings);
                    self.eval
                        .collect_child_counts_for_cond(tree, cond, &row.bindings);
                    let ctx = EvalCtx {
                        bindings: &row.bindings,
                        source: self.source,
                        file: self.file,
                        line_starts: &self.line_starts,
                        facts: FactView::Shared(&row.facts),
                        ops: &self.eval.ops,
                        anc_counts: &row.anc_counts,
                        anc_count_queries,
                        child_counts: &self.eval.child_counts,
                        window: Err(EvalReject::Undefined),
                    };
                    eval_result_to_flag(condition::eval_cond_with_windows(
                        cond,
                        &ctx,
                        values,
                        &mut self.eval.cond_scratch,
                    ))?
                }
            };
            if matched == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    /// Apply one `or_group` to `self.rows`, preloading facts for stream groups or filtering in place.
    pub(super) fn apply_or_group<T>(
        &mut self,
        tree: &T,
        or_group: &'a CompiledOrGroup,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
    {
        if window::or_group_has_file_stream(or_group) == Flag::Raised {
            for row in &mut self.rows {
                row.preload_or_group_facts(tree, or_group)?;
            }
            return Ok(());
        }
        self.next.clear();
        if self.next.capacity() > ROW_SCRATCH_RETAIN_CAP {
            self.next.shrink_to(ROW_SCRATCH_RETAIN_CAP);
        }
        let mut active = mem::take(&mut self.rows);
        for mut row in active.drain(..) {
            mem::swap(&mut self.facts, &mut row.facts);
            let keep = self.eval_or_group_with::<T, SharedFactPolicy>(
                tree,
                or_group,
                &row.bindings,
                &row.anc_counts,
                anc_count_queries,
            );
            mem::swap(&mut self.facts, &mut row.facts);
            if keep? == Flag::Raised {
                self.next.push(row);
            }
        }
        self.rows = mem::take(&mut self.next);
        self.next = active;
        Ok(())
    }
}

impl<N> FactRow<N>
where
    N: Copy,
{
    /// Preload lazy syntax facts needed by a file-stream `or` group for this row.
    fn preload_or_group_facts<T>(
        &mut self,
        tree: &T,
        or_group: &CompiledOrGroup,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
    {
        for read in or_group
            .0
            .iter()
            .flat_map(|branch| branch.iter())
            .flat_map(|cond| cond.reads.iter())
        {
            if has_fact(&self.facts, read.slot, read.property) == Flag::Raised {
                continue;
            }
            if let BoundLookup::Found(bound) = find_bound(&self.bindings, read.slot) {
                let val = match bound.node {
                    DirectBoundNode::Node(node) => tree.fact(node, read.property)?,
                    DirectBoundNode::Token { owner, token } => {
                        tree.token_fact(owner, token, read.property)?
                    }
                    DirectBoundNode::Leaf => SyntaxValue::Absent,
                };
                self.facts.push(FactEntry {
                    slot: read.slot,
                    prop: read.property,
                    val: Rc::new(val),
                });
            }
        }
        Ok(())
    }
}
