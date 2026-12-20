//! Lifetime and access of a worker's table handles.
use super::interface::RunServicePort;
use super::schema::SuspendedFrame;
use super::types::FrameSnapshot;
use super::types::OperatorsPoint;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileRunServicePort;
use crate::frame_owner::interface::FrameOwnerServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::constants::{SOFT_CAP_PREFIX_ACTIVE, SOFT_CAP_PREFIX_HITS};
use crate::prefix::interface::PrefixServicePort;
use crate::prefix::types::{PrefixEpoch, PrefixKindDispatch, PrefixScratch};
use crate::prepare::concepts::prefix::types::PrefixFingerprint;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort as _;
use crate::run::concepts::prefix_epoch::interface::PrefixEpochServicePort;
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
use crate::worker_write::types::WordBindingSlot;
use instrumentation::Instruments;
use ryo_table::table::types::WordMap;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::borrow::Borrow;
use std::marker::PhantomData;

impl<F: FrameOwnerServicePort> FrameAccessServicePort for F {
    type Store = F::Store;
    fn frame_state(&mut self) -> &mut FileBuffers<F::Store> {
        self.lend().0
    }
}

impl<W: FrameAccessServicePort> From<W> for SuspendedFrame<W> {
    fn from(mut worker: W) -> Self {
        let state = &mut worker.frame_state().scratch;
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
        let depth = prefix.suspended_depth;
        frame.suspended.push(FrameSnapshot {
            coloring,
            protection,
            original,
            original_dirty,
            #[cfg(debug_assertions)]
            original_released,
            known,
            known_epoch,
            entry_epoch,
        });
        Self { depth, worker }
    }
}

impl<W: FrameAccessServicePort> Drop for SuspendedFrame<W> {
    fn drop(&mut self) {
        let active = self.worker.frame_state();
        // Only the current scope may restore. At saturation the depth no longer
        // distinguishes scopes, so leave them restricted as for a leaked guard.
        let Some(prefix) = active.scratch.prefix.as_deref_mut() else {
            return;
        };
        if prefix.suspended_depth != self.depth || self.depth.0 == u32::MAX {
            // An abandoned restriction invalidates every enclosing snapshot.
            // The active frame stays restricted, but the saved tables can go.
            self.worker.discard_suspended();
            return;
        }
        let Some(caller) = active.suspended.pop() else {
            return;
        };
        prefix.suspended_depth.0 -= 1;
        self.worker.clear_dirty();
        let restored = &mut self.worker.frame_state().scratch;
        restored.coloring = caller.coloring;
        let protection = std::mem::replace(&mut restored.frame_protection, caller.protection);
        if let FrameProtection::Saved(nodes) = protection {
            restored.protected = nodes;
        }
        restored.frame = caller.original;
        restored.frame_dirty = caller.original_dirty;
        #[cfg(debug_assertions)]
        {
            restored.released_nodes = caller.original_released;
        }
        // Request seeds are shared. Carry invalidation across every enclosing
        // frame, but keep the caller's cache after a read-only restriction.
        let invalidated = restored.known_epoch != caller.entry_epoch;
        restored.known = caller.known;
        restored.known_epoch = caller.known_epoch;
        if invalidated {
            self.worker.clear_known();
        }
    }
}

/// Immutable producer and request observer shared by nested workers.
pub(super) struct RunPolicy<D, Files> {
    /// The selected recursive producer.
    driver: D,
    /// The observer for outer file requests.
    sessions: Files,
}

/// The worker owns its policy at the root and borrows it on a restricted frame.
pub(super) struct RunService<D, F, Files, Policy = RunPolicy<D, Files>> {
    /// Owned configuration or the caller's shared borrow.
    policy: Policy,
    /// The selected owner or its current restriction loan.
    frame: F,
    /// The driver and recorder types shared by all nesting levels.
    binding: PhantomData<RunPolicy<D, Files>>,
}
impl<D, F: FrameOwnerServicePort, Files: FileRunServicePort> RunService<D, F, Files> {
    /// Install the selected frame without resetting seeded data.
    pub(super) fn new<I>(driver: D, frame: F, bind: impl FnOnce(I) -> Files, instruments: I) -> Self
    where
        I: Instruments,
    {
        let sessions = bind(instruments);
        Self {
            policy: RunPolicy { driver, sessions },
            frame,
            binding: PhantomData,
        }
    }
}
impl<D, S: Tables, F: FrameOwnerServicePort<Store = S>, Files, Policy> AsRef<S>
    for RunService<D, F, Files, Policy>
{
    fn as_ref(&self) -> &S {
        &self.frame.view().0.store
    }
}
impl<D, S: Tables, F: FrameOwnerServicePort<Store = S>, Files, Policy> WorkerFrameServicePort<S>
    for RunService<D, F, Files, Policy>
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
    fn rows(&self, node: PlanNodeId) -> NodeRows<S::Reader<'_>> {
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
impl<D, S, F: FrameOwnerServicePort<Store = S>, Files: FileRunServicePort, Policy> RunServicePort<S>
    for RunService<D, F, Files, Policy>
where
    S: Tables,
    D: RunDriverServicePort<S>,
    Policy: Borrow<RunPolicy<D, Files>>,
{
    fn restricted_frame<'a>(
        &'a mut self,
    ) -> impl RunServicePort<S, Prefix = Self::Prefix, Kit = Self::Kit> + 'a
    where
        S: 'a,
    {
        let policy = self.policy.borrow();
        let start = policy
            .sessions
            .observer()
            .enter(OperatorsPoint::WorkerRestrict.into());
        let frame = self.frame.restricted_frame();
        policy.sessions.observer().leave(start, &[]);
        RunService {
            policy,
            frame,
            binding: PhantomData::<RunPolicy<D, Files>>,
        }
    }
    type Prefix = D::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.policy.borrow().driver.prefix()
    }
    type Kit = Files::Kit;
    type Demand<'a, P, R>
        = Files::Session<'a, D::Demand<'a, P, R>>
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
    fn file<'a, P, R>(
        &'a mut self,
    ) -> impl FnOnce(&'a mut P, &'a mut R) -> Self::Demand<'a, P, R> + 'a
    where
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a,
    {
        let RunPolicy { driver, sessions } = self.policy.borrow();
        let frame = self.frame.lend();
        move |inputs, resources| {
            let demand = D::Demand::from((driver, frame, inputs, resources));
            Files::Session::from((sessions, demand))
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
        let owner = self.policy.borrow().driver.prefix();
        let buffers = &mut self.frame.lend().0.scratch;
        move |resolve| <D::Prefix as PrefixServicePort>::Selection::from((owner, buffers, resolve))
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
    fn frame_owner(&mut self) -> &mut impl FrameOwnerServicePort<Store = S> {
        &mut self.frame
    }
    #[cfg(test)]
    fn split_frame(&mut self) -> TestFrame<'_, impl RunDriverServicePort<S>, S> {
        TestFrame {
            driver: &self.policy.borrow().driver,
            buffers: self.frame.lend().0,
        }
    }
}

impl PrefixEpochServicePort for PrefixScratch {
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

impl PrefixEpochServicePort for &mut PrefixScratch {
    fn bump_file_epoch(&mut self) -> PrefixEpoch {
        (**self).bump_file_epoch()
    }
    fn clear_file(&mut self) {
        (**self).clear_file();
    }
    fn end_file_and_shrink(&mut self) {
        (**self).end_file_and_shrink();
    }
    fn clear_request(&mut self) {
        (**self).clear_request();
    }
}

impl PrefixEpochServicePort for Box<PrefixScratch> {
    fn bump_file_epoch(&mut self) -> PrefixEpoch {
        (**self).bump_file_epoch()
    }
    fn clear_file(&mut self) {
        (**self).clear_file();
    }
    fn end_file_and_shrink(&mut self) {
        (**self).end_file_and_shrink();
    }
    fn clear_request(&mut self) {
        (**self).clear_request();
    }
}
