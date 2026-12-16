//! Lifetime and access of a worker's table handles.
use super::interface::RunServicePort;
use super::schema::SuspendedFrame;
use super::types::FrameIdentity;
use super::types::{EmptyRelationMask, OverflowEpoch, SourceSpelling, StopEpoch, WorkerStorage};
use super::types::{OperatorsPoint, WordBindingSlot};
use crate::compare::types::AnswerBank;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::types::FileLoan;
use crate::frame_owner::interface::FrameOwnerServicePort;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::constants::{SOFT_CAP_PREFIX_ACTIVE, SOFT_CAP_PREFIX_HITS};
use crate::prefix::interface::PrefixServicePort;
use crate::prefix::types::{PrefixEpoch, PrefixKindDispatch, PrefixScratch};
use crate::prepare::concepts::prefix::types::PrefixFingerprint;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort as _;
use crate::run::concepts::prefix_epoch::interface::PrefixEpochServicePort;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::types::NativeExtent;
#[cfg(test)]
use crate::run::types::TestFrame;
use crate::run::types::{
    FileBuffers, FrameColoring, FrameProtection, NodeRows, NodeTable, RunCounts,
};
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::types::PlanNodeId;
use crate::steps::types::RelationInput;
use crate::worker_frame::interface::WorkerFrameServicePort;
use crate::worker_write::interface::WorkerWriteServicePort;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, PackedColumn, RowCount, WordMap};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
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

impl<F: FrameOwnerServicePort> FrameAccessServicePort for F {
    type Store = F::Store;
    fn frame_state(&mut self) -> &mut FileBuffers<F::Store> {
        self.lend().0
    }
}

impl<'a, S: Tables, W: FrameAccessServicePort<Store = S>> From<&'a mut W>
    for SuspendedFrame<'a, S, W>
{
    fn from(worker: &'a mut W) -> Self {
        let state = &mut worker.frame_state().scratch;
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
        worker.clear_known();
        let frame = worker.frame_state();
        let entry_epoch = frame.scratch.known_epoch;
        let prefix = frame.scratch.prefix.get_or_insert_default().as_mut();
        prefix.suspended_depth.0 = prefix.suspended_depth.0.saturating_add(1);
        SuspendedFrame {
            identity,
            depth: prefix.suspended_depth,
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

impl<S: Tables, W: FrameAccessServicePort<Store = S>> Deref for SuspendedFrame<'_, S, W> {
    type Target = W;
    fn deref(&self) -> &W {
        self.worker
    }
}
impl<S: Tables, W: FrameAccessServicePort<Store = S>> DerefMut for SuspendedFrame<'_, S, W> {
    fn deref_mut(&mut self) -> &mut W {
        self.worker
    }
}
impl<S: Tables, W: FrameAccessServicePort<Store = S>> Drop for SuspendedFrame<'_, S, W> {
    fn drop(&mut self) {
        let active = self.worker.frame_state();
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
        // A swap can return the original worker under a newer guard. Only
        // the current scope may restore. At saturation the depth no longer
        // distinguishes scopes, so leave them restricted as for a leaked guard.
        let Some(prefix) = active.scratch.prefix.as_deref_mut() else {
            return;
        };
        if prefix.suspended_depth != self.depth || self.depth.0 == u32::MAX {
            return;
        }
        prefix.suspended_depth.0 -= 1;
        self.worker.clear_dirty();
        let restored = &mut self.worker.frame_state().scratch;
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
            self.worker.clear_known();
        }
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
impl<D, S: Tables, F: FrameOwnerServicePort<Store = S>, I> FrameAccessServicePort
    for RunService<D, F, I>
{
    type Store = S;
    fn frame_state(&mut self) -> &mut FileBuffers<S> {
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
        let start = self
            .instruments
            .enter(OperatorsPoint::WorkerRestrict.into());
        let loan = SuspendedFrame::from(self);
        loan.instruments.leave(start, &[]);
        loan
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
    fn file<'a, P, R>(
        &'a mut self,
    ) -> impl FnOnce(&'a mut P, &'a mut R) -> FileLoan<'a, I, Self::Demand<'a, P, R>> + 'a
    where
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a,
    {
        let driver = &self.driver;
        let observer = &self.instruments;
        let frame = self.frame.lend();
        move |inputs, resources| {
            let demand = D::Demand::from((driver, frame, inputs, resources));
            FileLoan::from((observer, demand))
        }
    }
    fn selection<'a, Resolve>(
        &'a mut self,
    ) -> impl FnOnce(
        Resolve,
    ) -> <Self::Prefix as PrefixServicePort>::Selection<
        'a,
        S::Table,
        S::Prepared,
        Resolve,
    > + 'a
    where
        S: 'a,
        Resolve: FnMut(RelationInput) -> NativeExtent + 'a,
        Self::Prefix: 'a,
    {
        let owner = self.driver.prefix();
        let buffers = &mut self.frame.lend().0.scratch;
        move |resolve| <D::Prefix as PrefixServicePort>::Selection::from((owner, buffers, resolve))
    }
    #[cfg(test)]
    fn frame(&self) -> &FileBuffers<S> {
        self.frame.view().0
    }
    #[cfg(test)]
    fn frame_mut(&mut self) -> &mut FileBuffers<S> {
        self.frame_state()
    }
    #[cfg(test)]
    fn frame_owner(&mut self) -> &mut impl FrameOwnerServicePort<Store = S> {
        &mut self.frame
    }
    #[cfg(test)]
    fn split_frame(&mut self) -> TestFrame<'_, impl RunDriverServicePort<S>, S> {
        TestFrame {
            driver: &self.driver,
            buffers: self.frame.lend().0,
        }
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
