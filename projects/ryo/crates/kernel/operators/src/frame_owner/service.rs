//! Publish request seeds and dictionary bindings on the caller-selected frame.

use super::interface::FrameOwnerServicePort;
use super::types::FrameLoan;
use crate::compare::constants::{
    SOFT_CAP_DYNAMIC_LOCAL, SOFT_CAP_PAGE_EXCEPTIONS, SOFT_CAP_PAGE_SLOTS, SOFT_CAP_TESTED_PAGES,
};
use crate::observation::interface::ObservationServicePort;
use crate::prefix::constants::{SOFT_CAP_PREFIX_ACTIVE, SOFT_CAP_PREFIX_HITS};
use crate::prefix::types::{PrefixEpoch, PrefixKindDispatch, PrefixScratch};
use crate::prepare::concepts::prefix::types::PrefixFingerprint;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort;
use crate::run::constants::ROWS_IN;
use crate::run::constants::{
    SOFT_CAP_DISTINCT_SLOTS, SOFT_CAP_FRAME_DIRTY, SOFT_CAP_GRAPH, SOFT_CAP_GRAPH_ADJ,
    SOFT_CAP_GRAPH_EDGES, SOFT_CAP_LINES, SOFT_CAP_NUMBERS, SOFT_CAP_SPELLING_BYTES,
    SOFT_CAP_TEMPORARIES,
};
use crate::run::schema::SlotReplacement;
use crate::run::types::{FileBuffers, OperatorsPoint, SourceSpelling, WorkerStorage};
use crate::run::types::{FrameSlot, FrameSlotEntry, KnownStop, SlotDirty, StopEpoch};
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use crate::worker_write::types::WordBindingSlot;
use crate::write_policy::interface::WritePolicyServicePort;
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::WordMap;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;
use std::hash::Hash;

use crate::compare::types::AnswerBank;
use crate::kernels::schema::GraphScratch;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::schema::SuspendedFrame;
use crate::run::types::{
    EmptyRelationMask, FrameColoring, FrameProtection, NodeRows, OverflowEpoch, RunCounts,
};
use crate::worker_frame::interface::WorkerFrameServicePort;
use crate::worker_write::interface::WorkerWriteServicePort;
use ryo_table::table::types::Count;

use crate::run::types::FilledRelations;
use ryo_table::table::types::RowBuffer;
use std::borrow::{Borrow, BorrowMut};
use std::marker::PhantomData;

impl<S: Tables, I, Storage: Borrow<(FileBuffers<S>, I)>, const ROOT: bool>
    Borrow<(FileBuffers<S>, I)> for FrameOwnerService<S, I, Storage, ROOT>
{
    fn borrow(&self) -> &(FileBuffers<S>, I) {
        self.storage.borrow()
    }
}
impl<S: Tables, I, Storage: BorrowMut<(FileBuffers<S>, I)>, const ROOT: bool>
    BorrowMut<(FileBuffers<S>, I)> for FrameOwnerService<S, I, Storage, ROOT>
{
    fn borrow_mut(&mut self) -> &mut (FileBuffers<S>, I) {
        self.storage.borrow_mut()
    }
}
impl<S: Tables, I, W: FrameAccessServicePort<Store = S> + Borrow<(FileBuffers<S>, I)>>
    Borrow<(FileBuffers<S>, I)> for SuspendedFrame<W>
{
    fn borrow(&self) -> &(FileBuffers<S>, I) {
        self.worker.borrow()
    }
}
impl<S: Tables, I, W: FrameAccessServicePort<Store = S> + BorrowMut<(FileBuffers<S>, I)>>
    BorrowMut<(FileBuffers<S>, I)> for SuspendedFrame<W>
{
    fn borrow_mut(&mut self) -> &mut (FileBuffers<S>, I) {
        self.worker.borrow_mut()
    }
}

/// The owner operates on its own storage or on an exclusive restriction loan.
pub(super) struct FrameOwnerService<
    S: Tables,
    I,
    Storage = (FileBuffers<S>, I),
    const ROOT: bool = true,
> {
    /// Owns the frame at the root and the restoration guard during a restriction.
    storage: Storage,
    /// The store type selected before the first restriction.
    store: PhantomData<S>,
    /// The write policy selected before the first restriction.
    policy: PhantomData<I>,
}
impl<S: Tables, I: WritePolicyServicePort> FrameOwnerService<S, I> {
    /// Retain the selected store for this worker's lifetime.
    pub(super) fn new<K>(store: S, instruments: K, select: impl FnOnce(K) -> I) -> Self
    where
        K: Instruments,
        I: WritePolicyServicePort<Kit = K>,
    {
        let instruments = select(instruments);
        let scratch = WorkerStorage {
            frame: Vec::new(),
            frame_dirty: Vec::new(),
            coloring: FrameColoring::Identity,
            #[cfg(debug_assertions)]
            released_nodes: FxHashSet::default(),
            fills: FilledRelations::default(),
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
            numbers: RowBuffer::default(),
            counts: RunCounts {
                nodes_made: 0.into(),
                step_runs: 0.into(),
            },
        };
        Self {
            storage: (
                FileBuffers {
                    store,
                    scratch,
                    suspended: Vec::new(),
                },
                instruments,
            ),
            store: PhantomData,
            policy: PhantomData,
        }
    }
}

impl<
    S: Tables,
    I: WritePolicyServicePort,
    Storage: BorrowMut<(FileBuffers<S>, I)>,
    const ROOT: bool,
> ObservationServicePort for FrameOwnerService<S, I, Storage, ROOT>
{
    type Kit = I::Kit;
    fn operation_observer(&self) -> &I::Kit {
        self.storage.borrow().1.observer()
    }
}
impl<
    S: Tables,
    I: WritePolicyServicePort,
    Storage: BorrowMut<(FileBuffers<S>, I)>,
    const ROOT: bool,
> FrameOwnerServicePort for FrameOwnerService<S, I, Storage, ROOT>
{
    fn restricted_frame<'a>(
        &'a mut self,
    ) -> impl FrameOwnerServicePort<Store = Self::Store, Kit = Self::Kit> + 'a
    where
        S: 'a,
    {
        // Only the unborrowed owner can observe a forgotten outermost loan.
        // A nested owner still has a live caller whose tables must survive.
        if ROOT {
            self.discard_suspended();
        }
        FrameOwnerService::<S, I, _, false> {
            storage: SuspendedFrame::from(FrameOwnerService::<S, I, _, false> {
                storage: self.storage.borrow_mut(),
                store: PhantomData,
                policy: PhantomData,
            }),
            store: PhantomData,
            policy: PhantomData,
        }
    }
    type Store = S;
    fn view(&self) -> FrameLoan<&FileBuffers<S>> {
        FrameLoan(&self.storage.borrow().0)
    }
    fn lend(&mut self) -> FrameLoan<&mut FileBuffers<S>> {
        FrameLoan(&mut self.storage.borrow_mut().0)
    }
}
impl<W: FrameAccessServicePort> FrameStorageServicePort for &mut W {
    type Table = <W::Store as PackTablesServicePort>::Table;
    fn clear_known(self) {
        let state = &mut self.frame_state().scratch;
        expire(&mut state.known_epoch, &mut state.known);
    }
    fn release_frame_slot(self, node: PlanNodeId) {
        let FileBuffers {
            store,
            scratch: state,
            ..
        } = self.frame_state();
        let slot_idx =
            usize::try_from(FrameSlot::from((&state.coloring, &state.protected, node)).0)
                .unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get_mut(slot_idx)
            && entry.owner == node
        {
            entry.owner = PlanNodeId::from(u32::MAX);
            if let NodeTable::Materialized(TableHandle::Owned(table)) =
                std::mem::replace(&mut entry.value, NodeTable::Absent)
            {
                store.release(table);
            }
        }
    }
    fn clear_dirty(self) {
        let FileBuffers {
            store,
            scratch: state,
            ..
        } = self.frame_state();
        for slot_id in state.frame_dirty.drain(..) {
            let Ok(slot_idx) = usize::try_from(slot_id.0) else {
                continue;
            };
            if let Some(entry) = state.frame.get_mut(slot_idx) {
                entry.owner = PlanNodeId::from(u32::MAX);
                entry.dirty = SlotDirty::Clean;
                if let NodeTable::Materialized(TableHandle::Owned(value)) =
                    std::mem::replace(&mut entry.value, NodeTable::Absent)
                {
                    store.release(value);
                }
            }
        }
    }
    fn discard_suspended(self) {
        let active = self.frame_state();
        for snapshot in active.suspended.drain(..) {
            for slot in snapshot.original {
                if let NodeTable::Materialized(TableHandle::Owned(value)) = slot.value {
                    active.store.release(value);
                }
            }
        }
    }
    fn clear_constants(self) {
        let FileBuffers {
            store,
            scratch: state,
            ..
        } = self.frame_state();
        for (_, node) in std::mem::take(&mut state.constants) {
            if let NodeTable::Materialized(TableHandle::Owned(value)) = node {
                store.release(value);
            }
        }
    }
    fn replace_frame(
        self,
        slot: FrameSlot,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement {
        let FileBuffers {
            store,
            scratch: state,
            ..
        } = self.frame_state();
        let frame = &mut state.frame;
        let dirty = &mut state.frame_dirty;
        let is_present = !matches!(value, NodeTable::Absent);
        let slot_idx = usize::try_from(slot.0).unwrap_or(usize::MAX);
        if let Some(entry) = frame.get_mut(slot_idx) {
            let was_absent = matches!(entry.value, NodeTable::Absent);
            let same_owner_present = !was_absent && entry.owner == node;
            if let NodeTable::Materialized(TableHandle::Owned(old)) =
                std::mem::replace(&mut entry.value, value)
            {
                store.release(old);
            }
            entry.owner = if is_present {
                node
            } else {
                PlanNodeId::from(u32::MAX)
            };
            if is_present && entry.dirty == SlotDirty::Clean {
                entry.dirty = SlotDirty::Queued;
                dirty.push(slot);
            }
            if same_owner_present {
                SlotReplacement::Overwritten
            } else {
                SlotReplacement::FirstWrite
            }
        } else {
            frame.resize_with(slot_idx, FrameSlotEntry::default);
            frame.push(FrameSlotEntry {
                owner: if is_present {
                    node
                } else {
                    PlanNodeId::from(u32::MAX)
                },
                value,
                dirty: if is_present {
                    SlotDirty::Queued
                } else {
                    SlotDirty::Clean
                },
            });
            if is_present {
                dirty.push(slot);
            }
            SlotReplacement::FirstWrite
        }
    }
    fn replace_constant(
        self,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement {
        let FileBuffers {
            store,
            scratch: state,
            ..
        } = self.frame_state();
        let previous = if matches!(value, NodeTable::Absent) {
            state.constants.remove(&node)
        } else {
            state.constants.insert(node, value)
        };
        match previous {
            Some(NodeTable::Materialized(TableHandle::Owned(old))) => {
                store.release(old);
                SlotReplacement::Overwritten
            }
            Some(NodeTable::Materialized(TableHandle::Lent(_)) | NodeTable::Empty) => {
                SlotReplacement::Overwritten
            }
            None | Some(NodeTable::Absent) => SlotReplacement::FirstWrite,
        }
    }
}

/// A wrapped epoch must never revive a stale answer.
fn expire(epoch: &mut StopEpoch, known: &mut [KnownStop]) {
    let next = epoch.0.wrapping_add(1);
    if next == 0 {
        for entry in known {
            entry.epoch = StopEpoch(0);
        }
        *epoch = StopEpoch(1);
    } else {
        *epoch = StopEpoch(next);
    }
}

impl<
    S: Tables,
    I: WritePolicyServicePort,
    Storage: BorrowMut<(FileBuffers<S>, I)>,
    const ROOT: bool,
> WorkerFrameServicePort<S> for FrameOwnerService<S, I, Storage, ROOT>
{
    fn writes<'loan>(&'loan mut self) -> impl WorkerWriteServicePort<Store = S> + 'loan
    where
        S: 'loan,
    {
        let (frame, instruments) = self.storage.borrow_mut();
        I::Writer::from((&*instruments, &mut frame.store))
    }
    fn counts(&self) -> RunCounts {
        let frame = &self.storage.borrow().0;
        RunCounts {
            nodes_made: frame.scratch.counts.nodes_made,
            step_runs: frame.scratch.counts.step_runs,
        }
    }
    fn rows(&self, node: PlanNodeId) -> NodeRows<S::Reader<'_>> {
        NodeRows::from((&self.storage.borrow().0, node))
    }
    fn table(&self, node: PlanNodeId) -> NodeTable<S::Table> {
        NodeTable::from((&self.storage.borrow().0, node))
    }
    fn seed(&mut self, node: PlanNodeId, value: S::Table) {
        let (frame, instruments) = self.storage.borrow_mut();
        let rows = frame.store.read(&value).rows();
        let input = MeasurementCount {
            name: ROWS_IN.into(),
            value: u64::try_from(usize::from(rows)).unwrap_or(u64::MAX).into(),
        };
        instruments.observer().measure_with_counts(
            OperatorsPoint::WorkerFrame.into(),
            &[input],
            || {
                let state = &mut frame.scratch;
                expire(&mut state.known_epoch, &mut state.known);
                let previous = state
                    .constants
                    .insert(node, NodeTable::Materialized(TableHandle::Owned(value)));
                if let Some(NodeTable::Materialized(TableHandle::Owned(old))) = previous {
                    frame.store.release(old);
                }
            },
        );
    }
    fn set_coloring(&mut self, coloring: FrameColoring) {
        // Coloring is optional. If the protected area cannot address every
        // node, use identity indexing for the whole frame before allocating it.
        let coloring = if let FrameColoring::Colored(table) = &coloring
            && usize::from(table.slot_count)
                .checked_add(table.node_to_slot.len())
                .is_none_or(|end| u32::try_from(end).is_err())
        {
            FrameColoring::Identity
        } else {
            coloring
        };
        let frame = &mut self.storage.borrow_mut().0;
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
        self.clear_dirty();
        self.clear_known();
        let state = &mut self.storage.borrow_mut().0.scratch;
        #[cfg(debug_assertions)]
        state.released_nodes.clear();
        if let Some(prefix) = state.prefix.as_mut() {
            clear_prefix_file(prefix);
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
        if ROOT {
            self.discard_suspended();
        }
        self.clear_dirty();
        self.clear_known();
        let frame = &mut self.storage.borrow_mut().0;
        let state = &mut frame.scratch;
        #[cfg(debug_assertions)]
        state.released_nodes.clear();
        state.fills.0.clear();
        state.pending_loans.clear();
        state.empty_fills_mask = EmptyRelationMask(0);
        state.empty_fills_overflow = OverflowEpoch(0);
        state.lines.clear();
        shrink_vec(&mut state.lines, Count::from(SOFT_CAP_LINES));
        state.spelling.0.clear();
        shrink_vec(&mut state.spelling.0, Count::from(SOFT_CAP_SPELLING_BYTES));
        state.numbers.0.clear();
        shrink_vec(&mut state.numbers.0, Count::from(SOFT_CAP_NUMBERS));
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
        if let Some(prefix) = frame.scratch.prefix.as_mut() {
            end_prefix_file_and_shrink(prefix);
        }
        clear_local(&mut frame.scratch.answers);
        frame.scratch.counts = RunCounts {
            nodes_made: 0.into(),
            step_runs: 0.into(),
        };
    }
    fn clear_file_memo(&mut self) {
        if ROOT {
            self.discard_suspended();
        }
        self.clear_dirty();
        self.clear_known();
        let frame = &mut self.storage.borrow_mut().0;
        let state = &mut frame.scratch;
        #[cfg(debug_assertions)]
        state.released_nodes.clear();
        state.fills.0.clear();
        state.pending_loans.clear();
        state.empty_fills_mask = EmptyRelationMask(0);
        state.empty_fills_overflow = OverflowEpoch(0);
        if let Some(prefix) = frame.scratch.prefix.as_mut() {
            clear_prefix_file(prefix);
        }
    }
    fn request_ended(&mut self) {
        if ROOT {
            self.discard_suspended();
        }
        self.clear_constants();
        // Indirect consumers can still have an Empty decision derived from a seed.
        self.clear_known();
        let state = &mut self.storage.borrow_mut().0.scratch;
        if matches!(state.frame_protection, FrameProtection::Inherited) {
            state.frame_protection = FrameProtection::Saved(std::mem::take(&mut state.protected));
        } else {
            state.protected.clear();
        }
        state.prepared.clear();
        state.steps.clear();
        if let Some(prefix) = state.prefix.as_mut() {
            clear_prefix_request(prefix);
        }
        clear_local(&mut state.answers);
    }
    fn protect(&mut self, nodes: &[PlanNodeId]) {
        for &node in nodes {
            let state = &mut self.storage.borrow_mut().0.scratch;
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
                    let _replaced = self.replace_frame(new_slot, node, moved);
                }
            }
        }
    }
    fn release_frame_nodes(&mut self, nodes: &[PlanNodeId]) {
        for &node in nodes {
            let state = &mut self.storage.borrow_mut().0.scratch;
            if state.protected.contains(&node) {
                continue;
            }
            self.release_frame_slot(node);
            #[cfg(debug_assertions)]
            {
                let _inserted = self
                    .storage
                    .borrow_mut()
                    .0
                    .scratch
                    .released_nodes
                    .insert(node);
            }
        }
    }
    fn word_slot<'a>(
        &'a mut self,
        slot: &'a S::Validated,
    ) -> WordBindingSlot<impl FnOnce(WordMap) + 'a>
    where
        S: 'a,
    {
        self.writes().word_slot(slot)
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
    shrink_map(&mut bank.dynamic_local, Count::from(SOFT_CAP_DYNAMIC_LOCAL));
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
    shrink_set(&mut walk.visited, cap);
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
    shrink_map(&mut queue.traversal.held, cap);
    if queue.traversal.queue.capacity() > limit {
        queue.traversal.queue.clear();
        queue.traversal.queue.shrink_to(limit);
    }
    shrink_set(&mut queue.traversal.emitted, cap);
}

/// Shrink an oversized `FxHashMap` back to `cap`.
fn shrink_map<K, V>(map: &mut FxHashMap<K, V>, cap: Count)
where
    K: Eq + Hash,
{
    let limit = usize::from(cap);
    if map.capacity() > limit {
        map.clear();
        map.shrink_to(limit);
    }
}
/// Shrink an oversized `FxHashSet` back to `cap`.
fn shrink_set<K>(set: &mut FxHashSet<K>, cap: Count)
where
    K: Eq + Hash,
{
    let limit = usize::from(cap);
    if set.capacity() > limit {
        set.clear();
        set.shrink_to(limit);
    }
}
/// Shrink an adjacency list vector and its inner edge lists back to soft caps.
fn shrink_adj<T>(lists: &mut Vec<Vec<T>>, outer: Count, inner: Count) {
    if lists.capacity() > usize::from(outer) {
        lists.clear();
        lists.shrink_to(usize::from(outer));
    } else {
        for list in lists {
            shrink_vec(list, inner);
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
        shrink_map(&mut self.edges.starts, edge_cap);
        shrink_vec(&mut self.edges.start_order, edge_cap);
        shrink_adj(&mut self.edges.outgoing, edge_cap, adj_cap);
        shrink_set(&mut self.edges.fixed, edge_cap);
        shrink_vec(&mut self.walk.stack, graph_cap);
        shrink_set(&mut self.walk.visited, graph_cap);
        shrink_vec(&mut self.walk.touched, graph_cap);
        shrink_vec(&mut self.walk.found, graph_cap);
        shrink_map(&mut self.runs, graph_cap);
        shrink_vec(&mut self.reached_rows, graph_cap);

        let comp = &mut self.components;
        shrink_map(&mut comp.slots, graph_cap);
        shrink_vec(&mut comp.nodes, graph_cap);
        shrink_adj(&mut comp.forward, graph_cap, adj_cap);
        shrink_adj(&mut comp.reverse, graph_cap, adj_cap);
        shrink_vec(&mut comp.visited, graph_cap);
        shrink_vec(&mut comp.cyclic, graph_cap);
        shrink_vec(&mut comp.finish, graph_cap);
        shrink_vec(&mut comp.walk, graph_cap);
        shrink_vec(&mut comp.pending, graph_cap);
        shrink_vec(&mut comp.members, graph_cap);
    }
}
// Only the frame owner's tests can take initialized storage out of its worker.
#[cfg(test)]
impl<S: Tables, I: WritePolicyServicePort> From<FrameOwnerService<S, I>> for FileBuffers<S> {
    fn from(owner: FrameOwnerService<S, I>) -> Self {
        owner.storage.0
    }
}
/// Advance the prefix file epoch, invalidating cached stamps on 32-bit wraparound.
fn bump_prefix_file_epoch(scratch: &mut PrefixScratch) -> PrefixEpoch {
    let next = scratch.file_epoch.0.wrapping_add(1);
    if next == 0 {
        let zero = PrefixEpoch(0);
        for state in &mut scratch.states {
            state.epoch = zero;
        }
        let spans = &mut scratch.span_epochs;
        spans.spans_valid_own.fill(zero);
        spans.spans_invalid_own.fill(zero);
        spans.spans_valid_whole.fill(zero);
        spans.spans_invalid_whole.fill(zero);
        spans.all_spans_valid_own = zero;
        spans.all_spans_invalid_own = zero;
        spans.all_spans_valid_whole = zero;
        spans.all_spans_invalid_whole = zero;
        scratch.file_epoch = PrefixEpoch(1);
    } else {
        scratch.file_epoch = PrefixEpoch(next);
    }
    scratch.file_epoch
}
/// Clear per-file prefix scratch in O(1) while retaining cross-file caches.
fn clear_prefix_file(scratch: &mut PrefixScratch) {
    let _epoch = bump_prefix_file_epoch(scratch);
    scratch.hit_positions.clear();
    scratch.multi_hits.clear();
    scratch.active_list.clear();
    scratch.kind_active.clear();
    scratch.pattern_active.clear();
    scratch.union_active.clear();
    scratch.desc_stack.0.clear();
}
/// Clear per-file prefix scratch and shrink oversized arenas to soft caps.
fn end_prefix_file_and_shrink(scratch: &mut PrefixScratch) {
    clear_prefix_file(scratch);
    let hits = Count::from(SOFT_CAP_PREFIX_HITS);
    let active = Count::from(SOFT_CAP_PREFIX_ACTIVE);
    shrink_vec(&mut scratch.hit_positions, hits);
    shrink_vec(&mut scratch.multi_hits, hits);
    shrink_vec(&mut scratch.active_list, active);
    shrink_vec(&mut scratch.kind_active, active);
    shrink_vec(&mut scratch.pattern_active, active);
    shrink_vec(&mut scratch.union_active, active);
    shrink_vec(&mut scratch.desc_stack.0, active);
}
/// Clear cross-file prefix worker caches at request end.
fn clear_prefix_request(scratch: &mut PrefixScratch) {
    end_prefix_file_and_shrink(scratch);
    scratch.root_matchers.clear();
    scratch.root_cache_fp = PrefixFingerprint(0);
    scratch.dispatch_cache = PrefixKindDispatch::default();
}
#[cfg(test)]
impl PrefixScratch {
    pub(crate) fn bump_file_epoch(&mut self) -> PrefixEpoch {
        bump_prefix_file_epoch(self)
    }
    pub(crate) fn clear_file(&mut self) {
        clear_prefix_file(self);
    }
    pub(crate) fn end_file_and_shrink(&mut self) {
        end_prefix_file_and_shrink(self);
    }
    pub(crate) fn clear_request(&mut self) {
        clear_prefix_request(self);
    }
}
