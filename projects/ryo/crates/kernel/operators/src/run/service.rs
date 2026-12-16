//! Lifetime and access of a worker's table handles.
use super::interface::RunServicePort;
use super::schema::SuspendedFrame;
use super::types::FrameIdentity;
use super::types::WordBindingSlot;
use super::types::{EmptyRelationMask, OverflowEpoch, SourceSpelling, StopEpoch, WorkerStorage};
use crate::compare::constants::{
    SOFT_CAP_DYNAMIC_LOCAL, SOFT_CAP_PAGE_EXCEPTIONS, SOFT_CAP_PAGE_SLOTS, SOFT_CAP_TESTED_PAGES,
};
use crate::compare::types::AnswerBank;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::types::FileLoan;
use crate::frame_owner::interface::FrameOwnerServicePort;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::constants::{SOFT_CAP_PREFIX_ACTIVE, SOFT_CAP_PREFIX_HITS};
use crate::prefix::interface::PrefixSelectionServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prefix::types::{PrefixEpoch, PrefixKindDispatch, PrefixScratch};
use crate::prepare::concepts::prefix::types::PrefixFingerprint;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort as _;
use crate::run::concepts::prefix_epoch::interface::PrefixEpochServicePort;
use crate::run::concepts::request_seed::interface::RequestSeedServicePort;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::constants::{
    SOFT_CAP_DISTINCT_SLOTS, SOFT_CAP_FRAME_DIRTY, SOFT_CAP_GRAPH, SOFT_CAP_GRAPH_ADJ,
    SOFT_CAP_GRAPH_EDGES, SOFT_CAP_LINES, SOFT_CAP_NUMBERS, SOFT_CAP_SPELLING_BYTES,
    SOFT_CAP_TEMPORARIES,
};
use crate::run::types::FrameSlot;
use crate::run::types::FrameSlotEntry;
#[cfg(test)]
use crate::run::types::TestFrame;
use crate::run::types::{
    EmptyRelationMask as RunEmptyRelationMask, FileBuffers, FrameColoring, FrameProtection,
    NodeRows, NodeTable, OverflowEpoch as RunOverflowEpoch, RunCounts, TableHandle,
};
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::types::PlanNodeId;
use crate::worker_frame::interface::WorkerFrameServicePort;
use crate::worker_write::interface::WorkerWriteServicePort;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count, PackedColumn, RowCount, WordBinding, WordMap};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::borrow::{Borrow, BorrowMut};
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

impl<S: Tables> From<S> for FileBuffers<S> {
    /// Own the store opened on this worker's thread and start with an empty frame and memo.
    fn from(store: S) -> Self {
        let scratch = WorkerStorage {
            identity: None,
            frame: Vec::new(),
            frame_dirty: Vec::new(),
            coloring: FrameColoring::Identity,
            #[cfg(debug_assertions)]
            released_nodes: FxHashSet::default(),
            fills: FxHashSet::default(),
            pending_loans: Vec::new(),
            known: Vec::new(),
            known_epoch: StopEpoch(1),
            empty_fills_mask: EmptyRelationMask(0),
            empty_fills_overflow: OverflowEpoch(0),
            constants: BTreeMap::new(),
            protected: FxHashSet::default(),
            frame_protection: FrameProtection::Root,
            made: Vec::new(),
            prepared_shapes: Vec::new(),
            shape_index: FxHashMap::default(),
            prepared: FxHashMap::default(),
            temporaries: Vec::new(),
            prefix: None,
            worklist: WorkQueue::default(),
            ordered_walk: Walk::default(),
            graph: GraphScratch::default(),
            steps: Vec::new(),
            answers: AnswerBank::default(),
            lines: Vec::new(),
            spelling: SourceSpelling::default(),
            projected: DistinctRows::default(),
            numbers: Vec::new(),
            counts: RunCounts {
                nodes_made: 0.into(),
                step_runs: 0.into(),
            },
        };
        Self { store, scratch }
    }
}

impl<'loan, S: Tables> WorkerWriteServicePort for &'loan mut S {
    type Store = S;
    fn prepare(&mut self, shape: &Shape) -> S::Prepared {
        S::prepare(self, shape)
    }
    fn write(&mut self, shape: &S::Prepared, room: RowCount) -> S::Writer {
        S::write(self, shape, room)
    }
    fn write_filled(&mut self, shape: &S::Prepared) -> S::Filler {
        S::write_filled(self, shape)
    }
    fn write_answers(&mut self, shape: &S::Prepared, room: RowCount) -> S::AnswerWriter {
        S::write_answers(self, shape, room)
    }
    fn release(&mut self, table: S::Table) {
        S::release(self, table);
    }
    fn population(
        &mut self,
        shape: &S::Prepared,
        packed: &[&S::Packed],
    ) -> Result<S::Table, TableError> {
        S::population(self, shape, packed)
    }
    fn columns<'t>(&self, table: &'t S::Table) -> impl TableColumns + Copy + 't + use<'loan, 't, S>
    where
        S: 't,
    {
        S::columns(self, table)
    }
    fn pack(
        &mut self,
        table: &S::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<S::Packed, TableError> {
        S::pack(self, table, origin, columns)
    }
}

impl<S: Tables> RequestSeedServicePort for &mut FileBuffers<S> {
    type Store = S;
    fn publish(self, node: PlanNodeId, value: S::Table) {
        self.clear_known();
        let _replaced =
            self.replace_constant(node, NodeTable::Materialized(TableHandle::Owned(value)));
    }
    fn publish_words(self, slot: &S::Validated, map: WordMap) {
        self.store.bind_words(slot, map);
    }
}

impl<S: Tables, F> WorkerFrameServicePort<S> for F
where
    for<'a> &'a mut F: RequestSeedServicePort<Store = S>,
    F: BorrowMut<FileBuffers<S>>,
{
    fn writes<'loan>(&'loan mut self) -> impl WorkerWriteServicePort<Store = S> + 'loan
    where
        S: 'loan,
    {
        let frame = self.borrow_mut();
        &mut frame.store
    }
    fn counts(&self) -> RunCounts {
        let frame = self.borrow();
        RunCounts {
            nodes_made: frame.scratch.counts.nodes_made,
            step_runs: frame.scratch.counts.step_runs,
        }
    }
    fn rows(&self, node: PlanNodeId) -> NodeRows<'_, S> {
        let frame = self.borrow();
        match <&NodeTable<_>>::from((&frame.scratch, node)) {
            NodeTable::Absent => NodeRows::Absent,
            NodeTable::Empty => NodeRows::Empty,
            NodeTable::Materialized(value) => {
                NodeRows::Materialized(frame.store.read(value.as_ref()))
            }
        }
    }
    fn table(&self, node: PlanNodeId) -> NodeTable<S::Table> {
        let frame = self.borrow();
        match <&NodeTable<_>>::from((&frame.scratch, node)) {
            NodeTable::Absent => NodeTable::Absent,
            NodeTable::Empty => NodeTable::Empty,
            NodeTable::Materialized(value) => NodeTable::Materialized(value.as_ref().clone()),
        }
    }
    fn seed(&mut self, node: PlanNodeId, value: S::Table) {
        self.publish(node, value);
    }
    fn set_coloring(&mut self, coloring: FrameColoring) {
        let frame = self.borrow_mut();
        let unchanged = match (&frame.scratch.coloring, &coloring) {
            (FrameColoring::Identity, FrameColoring::Identity) => true,
            (FrameColoring::Colored(current), FrameColoring::Colored(next)) => {
                current.fingerprint == next.fingerprint
                    && current.slot_count == next.slot_count
                    && current.node_to_slot == next.node_to_slot
            }
            _ => false,
        };
        if unchanged {
            return;
        }
        frame.clear_dirty();
        #[cfg(debug_assertions)]
        frame.scratch.released_nodes.clear();
        frame.clear_known();
        let state = &mut frame.scratch;
        if let Some(prefix) = state.prefix.as_mut() {
            prefix.clear_file();
        }
        let target_len = match &coloring {
            FrameColoring::Identity => 0_usize,
            FrameColoring::Colored(table) => usize::from(table.slot_count),
        };
        state.frame.clear();
        state.frame.shrink_to(target_len);
        state.frame.resize_with(target_len, FrameSlotEntry::default);
        state.coloring = coloring;
    }
    fn ended(&mut self) {
        let frame = self.borrow_mut();
        frame.clear_dirty();
        let state = &mut frame.scratch;
        #[cfg(debug_assertions)]
        state.released_nodes.clear();
        state.fills.clear();
        state.pending_loans.clear();
        state.empty_fills_mask = RunEmptyRelationMask(0);
        state.empty_fills_overflow = RunOverflowEpoch(0);
        state.lines.clear();
        shrink_vec(&mut state.lines, Count::from(SOFT_CAP_LINES));
        state.spelling.0.clear();
        shrink_vec(&mut state.spelling.0, Count::from(SOFT_CAP_SPELLING_BYTES));
        state.numbers.clear();
        shrink_vec(&mut state.numbers, Count::from(SOFT_CAP_NUMBERS));
        shrink_vec(&mut state.frame_dirty, Count::from(SOFT_CAP_FRAME_DIRTY));
        shrink_vec(&mut state.temporaries, Count::from(SOFT_CAP_TEMPORARIES));
        // Each projection starts a fresh epoch before reading the table.
        // At file end only the allocation limit matters.
        if state.projected.slots.len() > SOFT_CAP_DISTINCT_SLOTS {
            state.projected = DistinctRows::default();
        }
        state.graph.trim_after_file();
        let graph_cap = Count::from(SOFT_CAP_GRAPH);
        shrink_worklist(&mut state.worklist, graph_cap);
        shrink_ordered_dfs(&mut state.ordered_walk, graph_cap);
        frame.clear_known();
        if let Some(prefix) = frame.scratch.prefix.as_mut() {
            prefix.end_file_and_shrink();
        }
        clear_local(&mut frame.scratch.answers);
        frame.scratch.counts = RunCounts {
            nodes_made: 0.into(),
            step_runs: 0.into(),
        };
    }
    fn clear_file_memo(&mut self) {
        let frame = self.borrow_mut();
        frame.clear_dirty();
        let state = &mut frame.scratch;
        #[cfg(debug_assertions)]
        state.released_nodes.clear();
        state.fills.clear();
        state.pending_loans.clear();
        state.empty_fills_mask = RunEmptyRelationMask(0);
        state.empty_fills_overflow = RunOverflowEpoch(0);
        frame.clear_known();
        if let Some(prefix) = frame.scratch.prefix.as_mut() {
            prefix.clear_file();
        }
    }
    fn request_ended(&mut self) {
        let frame = self.borrow_mut();
        frame.clear_constants();
        // Indirect consumers can still have an Empty decision derived from a seed.
        frame.clear_known();
        let state = &mut frame.scratch;
        if matches!(state.frame_protection, FrameProtection::Inherited) {
            state.frame_protection = FrameProtection::Saved(std::mem::take(&mut state.protected));
        } else {
            state.protected.clear();
        }
        state.prepared.clear();
        state.steps.clear();
        if let Some(prefix) = state.prefix.as_mut() {
            prefix.clear_request();
        }
        clear_local(&mut state.answers);
    }
    fn protect(&mut self, nodes: &[PlanNodeId]) {
        let frame = self.borrow_mut();
        for &node in nodes {
            let state = &mut frame.scratch;
            let old_slot = FrameSlot::from((&state.coloring, &state.protected, node));
            if matches!(state.frame_protection, FrameProtection::Inherited) {
                if state.protected.contains(&node) {
                    continue;
                }
                state.frame_protection = FrameProtection::Saved(state.protected.clone());
            }
            if !state.protected.insert(node) {
                continue;
            }
            let new_slot = FrameSlot::from((&state.coloring, &state.protected, node));
            if old_slot != new_slot {
                let old_idx = usize::try_from(old_slot.0).unwrap_or(usize::MAX);
                if let Some(entry) = state.frame.get_mut(old_idx)
                    && entry.owner == node
                    && !matches!(entry.value, NodeTable::Absent)
                {
                    entry.owner = PlanNodeId::from(u32::MAX);
                    let moved = std::mem::replace(&mut entry.value, NodeTable::Absent);
                    let _replaced = frame.replace_frame(new_slot, node, moved);
                }
            }
        }
    }
    fn release_frame_nodes(&mut self, nodes: &[PlanNodeId]) {
        let frame = self.borrow_mut();
        for &node in nodes {
            let state = &mut frame.scratch;
            if state.protected.contains(&node) {
                continue;
            }
            frame.release_frame_slot(node);
            #[cfg(debug_assertions)]
            {
                let _inserted = frame.scratch.released_nodes.insert(node);
            }
        }
    }
    fn restricted_frame<'a>(&'a mut self) -> impl DerefMut<Target = Self> + 'a
    where
        S: 'a,
    {
        SuspendedFrame::from(self)
    }
    fn word_slot<'a>(
        &'a mut self,
        slot: &'a S::Validated,
    ) -> WordBindingSlot<impl FnOnce(WordMap) + 'a>
    where
        S: 'a,
    {
        match self.borrow_mut().store.words_bound(slot) {
            WordBinding::Bound => WordBindingSlot::Bound,
            WordBinding::Unbound => {
                WordBindingSlot::Vacant(move |map| self.publish_words(slot, map))
            }
        }
    }
}

impl<'a, S: Tables, W: BorrowMut<FileBuffers<S>>> From<&'a mut W> for SuspendedFrame<'a, S, W> {
    fn from(worker: &'a mut W) -> Self {
        let frame = worker.borrow_mut();
        let state = &mut frame.scratch;
        let identity = Arc::clone(
            state
                .identity
                .get_or_insert_with(|| Arc::new(FrameIdentity)),
        );
        let coloring = state.coloring.clone();
        let protection = std::mem::replace(&mut state.frame_protection, FrameProtection::Inherited);
        let original = std::mem::take(&mut state.frame);
        let original_dirty = std::mem::take(&mut state.frame_dirty);
        #[cfg(debug_assertions)]
        let original_released = std::mem::take(&mut state.released_nodes);
        let known = std::mem::take(&mut state.known);
        let known_epoch = state.known_epoch;
        frame.clear_known();
        let entry_epoch = frame.scratch.known_epoch;
        let prefix = frame.scratch.prefix.get_or_insert_default().as_mut();
        prefix.suspended_depth.0 = prefix.suspended_depth.0.saturating_add(1);
        SuspendedFrame {
            identity,
            worker,
            coloring,
            protection,
            original,
            original_dirty,
            #[cfg(debug_assertions)]
            original_released,
            known,
            known_epoch,
            entry_epoch,
        }
    }
}

impl<S: Tables, W: BorrowMut<FileBuffers<S>>> Deref for SuspendedFrame<'_, S, W> {
    type Target = W;
    fn deref(&self) -> &W {
        self.worker
    }
}
impl<S: Tables, W: BorrowMut<FileBuffers<S>>> DerefMut for SuspendedFrame<'_, S, W> {
    fn deref_mut(&mut self) -> &mut W {
        self.worker
    }
}
impl<S: Tables, W: BorrowMut<FileBuffers<S>>> Drop for SuspendedFrame<'_, S, W> {
    fn drop(&mut self) {
        let active = self.worker.borrow_mut();
        // DerefMut permits swapping whole workers. Treat a displaced scope
        // like a leaked restriction, never clear or rebind the replacement.
        if !active
            .scratch
            .identity
            .as_ref()
            .is_some_and(|id| Arc::ptr_eq(id, &self.identity))
        {
            return;
        }
        if let Some(restored_prefix) = active.scratch.prefix.as_deref_mut() {
            restored_prefix.suspended_depth.0 = restored_prefix.suspended_depth.0.saturating_sub(1);
        }
        active.clear_dirty();
        let restored = &mut active.scratch;
        std::mem::swap(&mut restored.coloring, &mut self.coloring);
        std::mem::swap(&mut restored.frame_protection, &mut self.protection);
        if let FrameProtection::Saved(nodes) = &mut self.protection {
            std::mem::swap(&mut restored.protected, nodes);
        }
        restored.frame = std::mem::take(&mut self.original);
        restored.frame_dirty = std::mem::take(&mut self.original_dirty);
        #[cfg(debug_assertions)]
        {
            restored.released_nodes = std::mem::take(&mut self.original_released);
        }
        // Request seeds are shared. Carry invalidation across every enclosing
        // frame, but keep the caller's cache after a read-only restriction.
        let invalidated = restored.known_epoch != self.entry_epoch;
        restored.known = std::mem::take(&mut self.known);
        restored.known_epoch = self.known_epoch;
        if invalidated {
            active.clear_known();
        }
    }
}

/// Truncate file-local IDs (`>= base_count`) and per-file path answers at file end.
fn clear_local(bank: &mut AnswerBank) {
    for slot in bank.dirty_local.drain(..) {
        if let Some(pages) = bank.matchers.get_mut(slot.0) {
            let slab = &mut pages.local;
            slab.slots.clear();
            slab.tested.clear();
            slab.exceptions.clear();
            shrink_vec(&mut slab.slots, Count::from(SOFT_CAP_PAGE_SLOTS));
            shrink_vec(&mut slab.tested, Count::from(SOFT_CAP_TESTED_PAGES));
            shrink_vec(&mut slab.exceptions, Count::from(SOFT_CAP_PAGE_EXCEPTIONS));
            pages.last_file = None;
        }
    }
    for key in bank.dirty_dynamic_base.drain(..) {
        if let Some(entry) = bank.dynamic_base.get_mut(&key) {
            entry.last_file = None;
        }
    }
    // A dictionary switch can already have drained the file-local entries.
    bank.dynamic_local.clear();
    if bank.dynamic_local.capacity() > SOFT_CAP_DYNAMIC_LOCAL {
        bank.dynamic_local.shrink_to(SOFT_CAP_DYNAMIC_LOCAL);
    }
}

/// Shrink `vec` back to `cap` (clearing first) only when its capacity exceeds `cap`.
#[inline]
fn shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.clear();
        vec.shrink_to(limit);
    }
}

/// Shrink oversized DFS scratch buffers back to `cap` at file boundaries; small files do no work.
fn shrink_ordered_dfs(walk: &mut Walk, cap: Count) {
    let limit = usize::from(cap);
    shrink_vec(&mut walk.ordered, cap);
    if walk.outgoing.capacity() > limit {
        walk.outgoing.clear();
        walk.outgoing.shrink_to(limit, |entry| entry.hash.0);
    }
    if walk.visited.capacity() > limit {
        walk.visited.clear();
        walk.visited.shrink_to(limit);
    }
    if walk.roots_seen.groups.capacity() > limit {
        walk.roots_seen.groups.clear();
        walk.roots_seen
            .groups
            .shrink_to(limit, |entry| entry.hash.0);
    }
    shrink_vec(&mut walk.stack, cap);
}

/// Shrink oversized worklist scratch buffers back to `cap` at file boundaries; small files do no work.
fn shrink_worklist(queue: &mut WorkQueue, cap: Count) {
    let limit = usize::from(cap);
    shrink_vec(&mut queue.walk.roots, cap);
    shrink_vec(&mut queue.walk.edges, cap);
    shrink_vec(&mut queue.lattice.states, cap);
    shrink_vec(&mut queue.lattice.above, cap);
    shrink_vec(&mut queue.lattice.joins, cap);
    shrink_vec(&mut queue.lattice.counts, cap);
    if queue.traversal.held.capacity() > limit {
        queue.traversal.held.clear();
        queue.traversal.held.shrink_to(limit);
    }
    if queue.traversal.queue.capacity() > limit {
        queue.traversal.queue.clear();
        queue.traversal.queue.shrink_to(limit);
    }
    if queue.traversal.emitted.capacity() > limit {
        queue.traversal.emitted.clear();
        queue.traversal.emitted.shrink_to(limit);
    }
}

/// One worker owns the store, its frame state and the immutable producer policy.
pub(super) struct RunService<D, F, I> {
    /// Shared producer evaluation logic.
    driver: D,
    /// External requests are measured separately from recursive node demands.
    instruments: I,
    /// Frame selected at the composition root.
    frame: F,
}
impl<D, F: FrameOwnerServicePort, I: Instruments> RunService<D, F, I> {
    /// Install the selected frame without resetting seeded data.
    pub(super) fn new(driver: D, frame: F, instruments: I) -> Self {
        Self {
            driver,
            instruments,
            frame,
        }
    }
}
impl<D, S: Tables, F: FrameOwnerServicePort<Store = S>, I> AsRef<S> for RunService<D, F, I> {
    fn as_ref(&self) -> &S {
        self.frame.view().0.as_ref()
    }
}
impl<D, S: Tables, F: FrameOwnerServicePort<Store = S>, I> Borrow<FileBuffers<S>>
    for RunService<D, F, I>
{
    fn borrow(&self) -> &FileBuffers<S> {
        self.frame.view().0
    }
}
impl<D, S: Tables, F: FrameOwnerServicePort<Store = S>, I> BorrowMut<FileBuffers<S>>
    for RunService<D, F, I>
{
    fn borrow_mut(&mut self) -> &mut FileBuffers<S> {
        self.frame.lend().0
    }
}
impl<D, S: Tables, F: FrameOwnerServicePort<Store = S>, I: Instruments> WorkerFrameServicePort<S>
    for RunService<D, F, I>
{
    fn writes<'loan>(&'loan mut self) -> impl WorkerWriteServicePort<Store = S> + 'loan
    where
        S: 'loan,
    {
        self.frame.writes()
    }
    fn counts(&self) -> RunCounts {
        self.frame.counts()
    }
    fn rows(&self, node: PlanNodeId) -> NodeRows<'_, S> {
        self.frame.rows(node)
    }
    fn table(&self, node: PlanNodeId) -> NodeTable<S::Table> {
        self.frame.table(node)
    }
    fn seed(&mut self, node: PlanNodeId, value: S::Table) {
        self.frame.seed(node, value);
    }
    fn set_coloring(&mut self, coloring: FrameColoring) {
        self.frame.set_coloring(coloring);
    }
    fn ended(&mut self) {
        self.frame.ended();
    }
    fn clear_file_memo(&mut self) {
        self.frame.clear_file_memo();
    }
    fn request_ended(&mut self) {
        self.frame.request_ended();
    }
    fn protect(&mut self, nodes: &[PlanNodeId]) {
        self.frame.protect(nodes);
    }
    fn release_frame_nodes(&mut self, nodes: &[PlanNodeId]) {
        self.frame.release_frame_nodes(nodes);
    }
    fn restricted_frame<'a>(&'a mut self) -> impl DerefMut<Target = Self> + 'a
    where
        S: 'a,
    {
        SuspendedFrame::from(self)
    }
    fn word_slot<'a>(
        &'a mut self,
        slot: &'a S::Validated,
    ) -> WordBindingSlot<impl FnOnce(WordMap) + 'a>
    where
        S: 'a,
    {
        self.frame.word_slot(slot)
    }
}
impl<D, S, F: FrameOwnerServicePort<Store = S>, I: Instruments> RunServicePort<S>
    for RunService<D, F, I>
where
    S: Tables,
    D: RunDriverServicePort<S>,
{
    type Prefix = D::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.driver.prefix()
    }
    type Kit = I;
    type Demand<'a, P, R>
        = D::Demand<'a, P, R>
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
    type File<'a, P, R>
        = FileLoan<'a, I, D::Demand<'a, P, R>>
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
    fn selection<'a>(&'a mut self) -> impl PrefixSelectionServicePort + 'a
    where
        S: 'a,
        Self::Prefix: 'a,
    {
        <D::Prefix as PrefixServicePort>::Selection::from((
            self.driver.prefix(),
            &mut self.frame.lend().0.scratch,
        ))
    }
    #[cfg(test)]
    fn frame(&self) -> &FileBuffers<S> {
        self.frame.view().0
    }
    #[cfg(test)]
    fn frame_mut(&mut self) -> &mut FileBuffers<S> {
        self.frame.lend().0
    }
    #[cfg(test)]
    fn split_frame(&mut self) -> TestFrame<'_, impl RunDriverServicePort<S>, S> {
        TestFrame {
            driver: &self.driver,
            buffers: self.frame.lend().0,
        }
    }
}

impl GraphScratch {
    /// Keep small graph allocations warm and bound oversized buffers at file end.
    fn trim_after_file(&mut self) {
        let edge_cap = Count::from(SOFT_CAP_GRAPH_EDGES);
        let graph_cap = Count::from(SOFT_CAP_GRAPH);
        let adj_cap = Count::from(SOFT_CAP_GRAPH_ADJ);

        shrink_vec(&mut self.edges.partition_columns, graph_cap);
        shrink_vec(&mut self.partition_kinds, graph_cap);
        if self.edges.groups.groups.capacity() > SOFT_CAP_GRAPH_EDGES {
            self.edges.groups.groups.clear();
            self.edges
                .groups
                .groups
                .shrink_to(SOFT_CAP_GRAPH_EDGES, |entry| entry.hash.0);
        }
        if self.edges.starts.capacity() > SOFT_CAP_GRAPH_EDGES {
            self.edges.starts.clear();
            self.edges.starts.shrink_to(SOFT_CAP_GRAPH_EDGES);
        }
        shrink_vec(&mut self.edges.start_order, edge_cap);
        if self.edges.outgoing.capacity() > SOFT_CAP_GRAPH_EDGES {
            self.edges.outgoing.clear();
            self.edges.outgoing.shrink_to(SOFT_CAP_GRAPH_EDGES);
        } else {
            for list in &mut self.edges.outgoing {
                shrink_vec(list, adj_cap);
            }
        }
        if self.edges.fixed.capacity() > SOFT_CAP_GRAPH_EDGES {
            self.edges.fixed.clear();
            self.edges.fixed.shrink_to(SOFT_CAP_GRAPH_EDGES);
        }
        shrink_vec(&mut self.walk.stack, graph_cap);
        if self.walk.visited.capacity() > SOFT_CAP_GRAPH {
            self.walk.visited.clear();
            self.walk.visited.shrink_to(SOFT_CAP_GRAPH);
        }
        shrink_vec(&mut self.walk.touched, graph_cap);
        shrink_vec(&mut self.walk.found, graph_cap);
        if self.runs.capacity() > SOFT_CAP_GRAPH {
            self.runs.clear();
            self.runs.shrink_to(SOFT_CAP_GRAPH);
        }
        shrink_vec(&mut self.reached_rows, graph_cap);

        let comp = &mut self.components;
        if comp.slots.capacity() > SOFT_CAP_GRAPH {
            comp.slots.clear();
            comp.slots.shrink_to(SOFT_CAP_GRAPH);
        }
        shrink_vec(&mut comp.nodes, graph_cap);
        if comp.forward.capacity() > SOFT_CAP_GRAPH {
            comp.forward.clear();
            comp.forward.shrink_to(SOFT_CAP_GRAPH);
        } else {
            for list in &mut comp.forward {
                shrink_vec(list, adj_cap);
            }
        }
        if comp.reverse.capacity() > SOFT_CAP_GRAPH {
            comp.reverse.clear();
            comp.reverse.shrink_to(SOFT_CAP_GRAPH);
        } else {
            for list in &mut comp.reverse {
                shrink_vec(list, adj_cap);
            }
        }
        shrink_vec(&mut comp.visited, graph_cap);
        shrink_vec(&mut comp.cyclic, graph_cap);
        shrink_vec(&mut comp.finish, graph_cap);
        shrink_vec(&mut comp.walk, graph_cap);
        shrink_vec(&mut comp.pending, graph_cap);
        shrink_vec(&mut comp.members, graph_cap);
    }
}

impl<'a, D, S, F: FrameOwnerServicePort<Store = S>, I, P, R>
    From<(&'a mut RunService<D, F, I>, &'a mut P, &'a mut R)>
    for FileLoan<'a, I, D::Demand<'a, P, R>>
where
    S: Tables,
    D: RunDriverServicePort<S>,
    I: Instruments,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    fn from(
        (worker, inputs, resources): (&'a mut RunService<D, F, I>, &'a mut P, &'a mut R),
    ) -> Self {
        let demand = D::Demand::from((&worker.driver, worker.frame.lend().0, inputs, resources));
        Self::from((&worker.instruments, demand))
    }
}

impl<File: DerefMut<Target = PrefixScratch>> PrefixEpochServicePort for File {
    fn bump_file_epoch(&mut self) -> PrefixEpoch {
        let next = self.file_epoch.0.wrapping_add(1);
        if next == 0 {
            for state in &mut self.states {
                state.epoch = PrefixEpoch(0);
            }
            self.span_epochs.spans_valid_own.fill(PrefixEpoch(0));
            self.span_epochs.spans_invalid_own.fill(PrefixEpoch(0));
            self.span_epochs.spans_valid_whole.fill(PrefixEpoch(0));
            self.span_epochs.spans_invalid_whole.fill(PrefixEpoch(0));
            self.span_epochs.all_spans_valid_own = PrefixEpoch(0);
            self.span_epochs.all_spans_invalid_own = PrefixEpoch(0);
            self.span_epochs.all_spans_valid_whole = PrefixEpoch(0);
            self.span_epochs.all_spans_invalid_whole = PrefixEpoch(0);
            self.file_epoch = PrefixEpoch(1);
        } else {
            self.file_epoch = PrefixEpoch(next);
        }
        self.file_epoch
    }
    /// Clear per-file prefix state in O(1) without releasing cross-file caches.
    fn clear_file(&mut self) {
        let _epoch = self.bump_file_epoch();
        self.hit_positions.clear();
        self.multi_hits.clear();
        self.active_list.clear();
        self.kind_active.clear();
        self.pattern_active.clear();
        self.union_active.clear();
        self.desc_stack.clear();
    }

    /// Clear per-file prefix state and shrink scratch arenas back to soft caps at file end.
    fn end_file_and_shrink(&mut self) {
        self.clear_file();
        if self.hit_positions.capacity() > SOFT_CAP_PREFIX_HITS {
            self.hit_positions.shrink_to(SOFT_CAP_PREFIX_HITS);
        }
        if self.multi_hits.capacity() > SOFT_CAP_PREFIX_HITS {
            self.multi_hits.shrink_to(SOFT_CAP_PREFIX_HITS);
        }
        if self.active_list.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            self.active_list.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
        if self.kind_active.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            self.kind_active.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
        if self.pattern_active.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            self.pattern_active.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
        if self.union_active.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            self.union_active.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
        if self.desc_stack.capacity() > SOFT_CAP_PREFIX_ACTIVE {
            self.desc_stack.shrink_to(SOFT_CAP_PREFIX_ACTIVE);
        }
    }

    /// Clear cross-file worker caches (`root_matchers`, `dispatch_cache`) at request end.
    fn clear_request(&mut self) {
        self.end_file_and_shrink();
        self.root_matchers.clear();
        self.root_cache_fp = PrefixFingerprint(0);
        self.dispatch_cache = PrefixKindDispatch::default();
    }
}
