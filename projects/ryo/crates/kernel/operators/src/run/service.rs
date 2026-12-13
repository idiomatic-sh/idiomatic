//! Lifetime and access of a worker's table handles.
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::prepare::types::{PlanNodeId, StepScope};
use crate::run::concepts::inputs::service::{
    absent_slot_entry, clear_known, frame_slot_of, stored,
};
use crate::run::interface::{
    Publication, RunBindings, WorkerFactory, WorkerFills, WorkerFrame, WorkerMemo, WorkerResults,
    WorkerTables,
};
use crate::run::types::{
    FileBuffers, FrameColoring, FrameSlot, FrameSlotEntry, NodeRows, NodeTable, RunCounts,
    SlotDirty, TableHandle,
};
use ryo_table::{
    CellWord, PackTables, PackedColumn, PopulationEquality, RowCount, Shape, StoreFactory,
    StoredRead, TableColumns, TableError, Tables, WordMap, WorkerShare,
};
/// Compose the worker buffer lifecycle with a particular table factory at the edge.
#[derive(Clone, Debug)]
pub struct WorkerStores<F, I> {
    /// Table implementation selected for this run.
    stores: F,
    /// Same observer as the worker's other services.
    instruments: I,
}

impl<F: StoreFactory, I: Instruments> WorkerStores<F, I> {
    /// Retain the factory chosen for worker and coordinator stores.
    #[must_use = "install the worker factory on the scan and cross-file services"]
    pub const fn new(stores: F, instruments: I) -> Self {
        Self {
            stores,
            instruments,
        }
    }
}

impl<F: StoreFactory, I: Instruments> StoreFactory for WorkerStores<F, I> {
    type Store = F::Store;

    fn worker(&self, share: WorkerShare) -> Self::Store {
        self.stores.worker(share)
    }
}

impl<F: StoreFactory, I: Instruments> WorkerFactory for WorkerStores<F, I> {
    fn open(&self, share: WorkerShare) -> FileBuffers<Self::Store> {
        let start = self
            .instruments
            .enter(crate::run::types::OperatorsPoint::WorkerOpen.into());
        let store = self.worker(share);
        let buffers = FileBuffers::from(super::types::WorkerStorage {
            store,
            frame: Vec::new(),
            frame_dirty: Vec::new(),
            coloring: FrameColoring::Identity,
            #[cfg(debug_assertions)]
            released_nodes: rustc_hash::FxHashSet::default(),
            fills: rustc_hash::FxHashSet::default(),
            known: Vec::new(),
            known_epoch: super::types::StopEpoch(1),
            empty_fills_mask: super::types::EmptyRelationMask(0),
            empty_fills_overflow: super::types::OverflowEpoch(0),
            constants: std::collections::BTreeMap::new(),
            protected: rustc_hash::FxHashSet::default(),
            made: Vec::new(),
            prepared_shapes: Vec::new(),
            shape_index: rustc_hash::FxHashMap::default(),
            prepared: rustc_hash::FxHashMap::default(),
            temporaries: Vec::new(),
            prefix: None,
            worklist:
                crate::operator_catalog::collections::operators::worklist::item::WorkQueue::default(
                ),
            ordered_walk:
                crate::operator_catalog::collections::operators::ordered_dfs::item::Walk::default(),
            graph: crate::kernels::schema::GraphScratch::default(),
            steps: Vec::new(),
            answers: crate::compare::types::AnswerBank::default(),
            lines: Vec::new(),
            spelling: super::types::SourceSpelling::default(),
            projected: crate::run::concepts::row_groups::schema::DistinctRows::default(),
            numbers: Vec::new(),
            counts: RunCounts {
                nodes_made: 0.into(),
                step_runs: 0.into(),
            },
        });
        self.instruments.leave(start, &[]);
        buffers
    }
}
impl<S: Tables> WorkerResults<S> for FileBuffers<S> {
    fn counts(&self) -> RunCounts {
        RunCounts {
            nodes_made: self.as_ref().counts.nodes_made,
            step_runs: self.as_ref().counts.step_runs,
        }
    }
    fn rows(&self, node: PlanNodeId) -> NodeRows<'_, S> {
        match stored(self, node) {
            NodeTable::Absent => NodeRows::Absent,
            NodeTable::Empty => NodeRows::Empty,
            NodeTable::Materialized(value) => {
                NodeRows::Materialized(self.as_ref().store.read(value.as_ref()))
            }
        }
    }
    fn table(&self, node: PlanNodeId) -> NodeTable<S::Table> {
        match stored(self, node) {
            NodeTable::Absent => NodeTable::Absent,
            NodeTable::Empty => NodeTable::Empty,
            NodeTable::Materialized(value) => NodeTable::Materialized(value.as_ref().clone()),
        }
    }
}
impl<S: Tables> WorkerFrame<S> for FileBuffers<S> {
    fn seed(&mut self, node: PlanNodeId, value: S::Table) {
        let state = self.as_mut();
        clear_known(&mut state.known, &mut state.known_epoch);
        let _replaced = replace_constant(
            &mut state.store,
            &mut state.constants,
            node,
            NodeTable::Materialized(TableHandle::Owned(value)),
        );
    }
    fn set_coloring(&mut self, coloring: FrameColoring) {
        let state = self.as_mut();
        let unchanged = match (&state.coloring, &coloring) {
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
        clear_dirty(&mut state.store, &mut state.frame, &mut state.frame_dirty);
        #[cfg(debug_assertions)]
        state.released_nodes.clear();
        clear_known(&mut state.known, &mut state.known_epoch);
        if let Some(prefix) = state.prefix.as_deref_mut() {
            crate::run::concepts::prefix::service::clear_file(prefix);
        }
        let target_len = match &coloring {
            FrameColoring::Identity => 0_usize,
            FrameColoring::Colored(table) => usize::from(table.slot_count),
        };
        state.frame.clear();
        state.frame.shrink_to(target_len);
        state.frame.resize_with(target_len, absent_slot_entry);
        state.coloring = coloring;
    }
    fn ended(&mut self) {
        use crate::run::constants::{
            SOFT_CAP_FRAME_DIRTY, SOFT_CAP_GRAPH, SOFT_CAP_LINES, SOFT_CAP_NUMBERS,
            SOFT_CAP_SPELLING_BYTES, SOFT_CAP_TEMPORARIES,
        };

        let state = self.as_mut();
        clear_dirty(&mut state.store, &mut state.frame, &mut state.frame_dirty);
        #[cfg(debug_assertions)]
        state.released_nodes.clear();
        state.fills.clear();
        state.empty_fills_mask = crate::run::types::EmptyRelationMask(0);
        state.empty_fills_overflow = crate::run::types::OverflowEpoch(0);
        state.lines.clear();
        shrink_vec(&mut state.lines, ryo_table::Count::from(SOFT_CAP_LINES));
        state.spelling.0.clear();
        shrink_vec(
            &mut state.spelling.0,
            ryo_table::Count::from(SOFT_CAP_SPELLING_BYTES),
        );
        state.numbers.clear();
        shrink_vec(&mut state.numbers, ryo_table::Count::from(SOFT_CAP_NUMBERS));
        shrink_vec(
            &mut state.frame_dirty,
            ryo_table::Count::from(SOFT_CAP_FRAME_DIRTY),
        );
        shrink_vec(
            &mut state.temporaries,
            ryo_table::Count::from(SOFT_CAP_TEMPORARIES),
        );
        crate::run::concepts::resources::service::clear(&mut state.projected);
        crate::run::concepts::resources::service::shrink_graph_scratch(&mut state.graph);
        let graph_cap = ryo_table::Count::from(SOFT_CAP_GRAPH);
        crate::operator_catalog::collections::operators::worklist::item::shrink_to_cap(
            &mut state.worklist,
            graph_cap,
        );
        crate::operator_catalog::collections::operators::ordered_dfs::item::shrink_to_cap(
            &mut state.ordered_walk,
            graph_cap,
        );
        clear_known(&mut state.known, &mut state.known_epoch);
        if let Some(prefix) = state.prefix.as_deref_mut() {
            crate::run::concepts::prefix::service::end_file_and_shrink(prefix);
        }
        crate::compare::service::clear_local(&mut state.answers);
        state.counts = RunCounts {
            nodes_made: 0.into(),
            step_runs: 0.into(),
        };
    }
    fn clear_file_memo(&mut self) {
        let state = self.as_mut();
        clear_dirty(&mut state.store, &mut state.frame, &mut state.frame_dirty);
        #[cfg(debug_assertions)]
        state.released_nodes.clear();
        state.fills.clear();
        state.empty_fills_mask = crate::run::types::EmptyRelationMask(0);
        state.empty_fills_overflow = crate::run::types::OverflowEpoch(0);
        clear_known(&mut state.known, &mut state.known_epoch);
        if let Some(prefix) = state.prefix.as_deref_mut() {
            crate::run::concepts::prefix::service::clear_file(prefix);
        }
    }
    fn request_ended(&mut self) {
        let state = self.as_mut();
        clear_constants(&mut state.store, &mut state.constants);
        state.protected.clear();
        state.prepared.clear();
        state.steps.clear();
        if let Some(prefix) = state.prefix.as_deref_mut() {
            crate::run::concepts::prefix::service::clear_request(prefix);
        }
        crate::compare::service::clear_local(&mut state.answers);
    }
    fn protect(&mut self, nodes: &[PlanNodeId]) {
        let state = self.as_mut();
        for &node in nodes {
            let old_slot = frame_slot_of(&state.coloring, &state.protected, node);
            if !state.protected.insert(node) {
                continue;
            }
            let new_slot = frame_slot_of(&state.coloring, &state.protected, node);
            if old_slot != new_slot {
                let old_idx = usize::try_from(old_slot.0).unwrap_or(usize::MAX);
                if let Some(entry) = state.frame.get_mut(old_idx)
                    && entry.owner == node
                    && !matches!(entry.value, NodeTable::Absent)
                {
                    entry.owner = PlanNodeId::from(u32::MAX);
                    let moved = std::mem::replace(&mut entry.value, NodeTable::Absent);
                    let _replaced = replace_frame(
                        &mut state.store,
                        &mut state.frame,
                        &mut state.frame_dirty,
                        new_slot,
                        node,
                        moved,
                    );
                }
            }
        }
    }
    fn release_frame_nodes(&mut self, nodes: &[PlanNodeId]) {
        let state = self.as_mut();
        for &node in nodes {
            if state.protected.contains(&node) {
                continue;
            }
            let slot_idx =
                usize::try_from(frame_slot_of(&state.coloring, &state.protected, node).0)
                    .unwrap_or(usize::MAX);
            if let Some(entry) = state.frame.get_mut(slot_idx)
                && entry.owner == node
            {
                entry.owner = PlanNodeId::from(u32::MAX);
                if let NodeTable::Materialized(TableHandle::Owned(table)) =
                    std::mem::replace(&mut entry.value, NodeTable::Absent)
                {
                    state.store.release(table);
                }
            }
            #[cfg(debug_assertions)]
            {
                let _inserted = state.released_nodes.insert(node);
            }
        }
    }
    fn with_restricted_frame<R>(&mut self, visit: impl FnOnce(&mut Self) -> R) -> R {
        let state = self.as_mut();
        let original = std::mem::take(&mut state.frame);
        let original_dirty = std::mem::take(&mut state.frame_dirty);
        #[cfg(debug_assertions)]
        let original_released = std::mem::take(&mut state.released_nodes);
        let known = std::mem::take(&mut state.known);
        let known_epoch = state.known_epoch;
        clear_known(&mut state.known, &mut state.known_epoch);
        let prefix = state.prefix_mut();
        prefix.suspended_depth.0 = prefix.suspended_depth.0.saturating_add(1);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| visit(self)));
        let restored = self.as_mut();
        if let Some(restored_prefix) = restored.prefix.as_deref_mut() {
            restored_prefix.suspended_depth.0 = restored_prefix.suspended_depth.0.saturating_sub(1);
        }
        clear_dirty(
            &mut restored.store,
            &mut restored.frame,
            &mut restored.frame_dirty,
        );
        restored.frame = original;
        restored.frame_dirty = original_dirty;
        #[cfg(debug_assertions)]
        {
            restored.released_nodes = original_released;
        }
        restored.known = known;
        restored.known_epoch = known_epoch;
        match result {
            Ok(answer) => answer,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }
}
impl<S: Tables> WorkerTables<S> for FileBuffers<S> {
    fn prepare(&mut self, shape: &Shape) -> S::Prepared {
        self.as_mut().store.prepare(shape)
    }
    fn write(&mut self, shape: &S::Prepared, room: RowCount) -> S::Writer {
        self.as_mut().store.write(shape, room)
    }
    fn write_prefix(&mut self, shape: &S::Prepared, source: &impl StoredRead) -> S::Writer {
        self.as_mut().store.write_prefix(shape, source)
    }
    fn write_answers(&mut self, shape: &S::Prepared, room: RowCount) -> S::AnswerWriter {
        self.as_mut().store.write_answers(shape, room)
    }
    fn population(
        &mut self,
        shape: &S::Prepared,
        packed: &[&S::Packed],
    ) -> Result<S::Table, TableError> {
        self.as_mut().store.population(shape, packed)
    }
    fn same_rows(&self, left: &S::Table, right: &S::Table) -> PopulationEquality {
        self.as_ref().store.same_rows(left, right)
    }
    fn release(&mut self, value: S::Table) {
        self.as_mut().store.release(value);
    }
    fn read<'t>(&mut self, value: &'t S::Table) -> S::Reader<'t>
    where
        S: 't,
    {
        self.as_ref().store.read(value)
    }
}
impl<S: Tables> WorkerFills<S> for FileBuffers<S> {
    fn write_filled(&mut self, shape: &S::Prepared) -> S::Filler {
        self.as_mut().store.write_filled(shape)
    }
    fn filled(&mut self, filler: S::Filler) -> Result<S::Validated, TableError> {
        self.as_mut().store.filled(filler)
    }
    fn raw<'t>(&self, slot: &'t S::Validated) -> impl TableColumns + Copy + 't + use<'t, S>
    where
        S: 't,
    {
        self.as_ref().store.raw(slot)
    }
    fn bind_words(&mut self, slot: &S::Validated, make: impl FnOnce() -> WordMap) {
        self.as_mut().store.bind_words(slot, make);
    }
    fn bound(&self, slot: &S::Validated) -> S::Table {
        self.as_ref().store.bound(slot)
    }
}
impl<S: Tables> WorkerMemo<S> for FileBuffers<S> {
    fn clear_temporary_subgraph(&mut self, nodes: &[PlanNodeId]) {
        let state = self.as_mut();
        for &node in nodes {
            let slot_idx =
                usize::try_from(frame_slot_of(&state.coloring, &state.protected, node).0)
                    .unwrap_or(usize::MAX);
            if let Some(entry) = state.frame.get_mut(slot_idx)
                && entry.owner == node
            {
                entry.owner = PlanNodeId::from(u32::MAX);
                if let NodeTable::Materialized(TableHandle::Owned(table)) =
                    std::mem::replace(&mut entry.value, NodeTable::Absent)
                {
                    state.store.release(table);
                }
            }
            if let Some(known) = state
                .known
                .get_mut(crate::prepare::concepts::demands::service::plan_index(node).0)
            {
                known.epoch = crate::run::types::StopEpoch(0);
            }
        }
    }
    fn counted(&mut self, node: PlanNodeId) {
        use super::types::Materialization::{Counted, Unseen};
        let state = self.as_mut();
        let ordinal = crate::prepare::concepts::demands::service::plan_index(node).0;
        let first_run = if let Some(made) = state.made.get_mut(ordinal) {
            std::mem::replace(made, Counted) == Unseen
        } else {
            state.made.resize(ordinal, Unseen);
            state.made.push(Counted);
            true
        };
        if first_run {
            state.counts.nodes_made = (u64::from(state.counts.nodes_made) + 1).into();
        }
        state.counts.step_runs = (u64::from(state.counts.step_runs) + 1).into();
    }
}
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::run::types::SlotReplacement;
use instrumentation::Instruments;

impl<S: Tables> PackTables for FileBuffers<S> {
    type Table = S::Table;
    type Packed = S::Packed;
    fn columns<'t>(&self, table: &'t S::Table) -> impl TableColumns + Copy + 't + use<'t, S>
    where
        Self: 't,
    {
        self.as_ref().store.columns(table)
    }
    fn pack(
        &mut self,
        table: &S::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<S::Packed, TableError> {
        self.as_mut().store.pack(table, origin, columns)
    }
}

/// Demand-driven evaluator; immutable collaborators are installed once.
#[derive(Clone, Debug)]
pub struct RunService<K, T, I> {
    /// Kernels used to bind or execute the prepared call.
    kernels: K,
    /// Row-free decisions consulted before pulling inputs.
    stops: T,
    /// Observer supplied by the composition root.
    instruments: I,
}
impl<K, T, I: Instruments> OperationInstruments for RunService<K, T, I> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<K: KernelPrepare, T: Send + Sync, I: Instruments> RunService<K, T, I> {
    /// Install the same kernels, early checks and observer for all nested producer calls.
    pub fn new(kernels: K, stops: T, instruments: I) -> Self
    where
        K: ScalarFamily,
        T: ScalarFamily<Selection = K::Selection>,
    {
        Self {
            kernels,
            stops,
            instruments,
        }
    }
}

impl<K, T, I> RunBindings for RunService<K, T, I> {
    type Kernels = K;
    type Stops = T;
    fn kernels(&self) -> &K {
        &self.kernels
    }
    fn stops(&self) -> &T {
        &self.stops
    }
}
/// Sparsely release only the physical file-local frame slots written during the current file,
/// keeping the `frame` buffer intact to avoid per-file full-length clears and resizes.
fn clear_dirty<S>(store: &mut S, frame: &mut [FrameSlotEntry<S::Table>], dirty: &mut Vec<FrameSlot>)
where
    S: Tables,
{
    for slot_id in dirty.drain(..) {
        let Ok(slot_idx) = usize::try_from(slot_id.0) else {
            continue;
        };
        if let Some(entry) = frame.get_mut(slot_idx) {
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

/// Return uniquely owned request-wide constant storage to this worker.
fn clear_constants<S>(
    store: &mut S,
    constants: &mut std::collections::BTreeMap<PlanNodeId, NodeTable<TableHandle<S::Table>>>,
) where
    S: Tables,
{
    for (_, node) in std::mem::take(constants) {
        if let NodeTable::Materialized(TableHandle::Owned(value)) = node {
            store.release(value);
        }
    }
}

impl<Owner: OperationInstruments> crate::run::concepts::evaluate::interface::OutputInstallation
    for Owner
{
    fn install<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        node: PlanNodeId,
        value: NodeTable<TableHandle<S::Table>>,
        scope: StepScope,
    ) where
        S: Tables,
    {
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::install)).into();
        let start = kit.enter(point);

        let state = buffers.as_mut();
        let overwritten = match scope {
            StepScope::CrossFile => {
                replace_constant(&mut state.store, &mut state.constants, node, value)
            }
            StepScope::PerFile => {
                #[cfg(debug_assertions)]
                if matches!(state.coloring, FrameColoring::Colored(_)) {
                    debug_assert!(
                        !state.released_nodes.contains(&node),
                        "writing PlanNodeId({node:?}) after static release in same file"
                    );
                }
                let slot = frame_slot_of(&state.coloring, &state.protected, node);
                replace_frame(
                    &mut state.store,
                    &mut state.frame,
                    &mut state.frame_dirty,
                    slot,
                    node,
                    value,
                )
            }
        };
        if overwritten == SlotReplacement::Overwritten {
            clear_known(&mut state.known, &mut state.known_epoch);
        }
        kit.outcome(point, overwritten.into());
        kit.leave(start, &[]);
    }
}

/// Replace one file-local frame entry at physical `slot` and record it in `dirty` at most once per file.
fn replace_frame<S>(
    store: &mut S,
    frame: &mut Vec<FrameSlotEntry<S::Table>>,
    dirty: &mut Vec<FrameSlot>,
    slot: FrameSlot,
    node: PlanNodeId,
    value: NodeTable<TableHandle<S::Table>>,
) -> SlotReplacement
where
    S: Tables,
{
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
        frame.resize_with(slot_idx, absent_slot_entry);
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

/// Replace one request-wide constant without stranding the previous table.
fn replace_constant<S>(
    store: &mut S,
    constants: &mut std::collections::BTreeMap<PlanNodeId, NodeTable<TableHandle<S::Table>>>,
    node: PlanNodeId,
    value: NodeTable<TableHandle<S::Table>>,
) -> SlotReplacement
where
    S: Tables,
{
    let previous = if matches!(value, NodeTable::Absent) {
        constants.remove(&node)
    } else {
        constants.insert(node, value)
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

impl<D, S: Tables, P, R> Publication for crate::kernels::types::Evaluation<'_, D, S, P, R> {
    type Table = S::Table;
    fn publish(&mut self, value: S::Table) {
        if usize::from(self.buffers.as_ref().store.read(&value).rows()) == 0 {
            self.buffers.as_mut().store.release(value);
            self.output = NodeTable::Empty;
        } else {
            self.output = NodeTable::Materialized(TableHandle::Owned(value));
        }
    }

    fn publish_optional(&mut self, value: Option<S::Table>) {
        match value {
            None => self.output = NodeTable::Empty,
            Some(table) => self.publish(table),
        }
    }
}
/// Shrink `vec` back to `cap` (clearing first) only when its capacity exceeds `cap`.
#[inline]
fn shrink_vec<T>(vec: &mut Vec<T>, cap: ryo_table::Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.clear();
        vec.shrink_to(limit);
    }
}
