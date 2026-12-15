//! Lifetime and access of a worker's table handles.
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::prepare::types::StepScope;
use crate::run::concepts::inputs::service::{
    absent_slot_entry, clear_known, frame_slot_of, stored,
};
use crate::run::types::{
    FileBuffers, FrameColoring, FrameSlot, FrameSlotEntry, NodeRows, NodeTable, RunCounts,
    SlotDirty, TableHandle,
};
use crate::steps::types::PlanNodeId;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _, table::types::WordMap,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_table::{
    table::{
        errors::TableError,
        schema::Shape,
        types::{CellWord, PackedColumn, RowCount},
    },
    table_columns::interface::TableColumnsServicePort as TableColumns,
};

impl<S: Tables> From<S> for FileBuffers<S> {
    /// Own the store opened on this worker's thread and start with an empty frame and memo.
    fn from(store: S) -> Self {
        let scratch = super::types::WorkerStorage {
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
            worklist: WorkQueue::default(),
            ordered_walk:
                crate::operator_catalog::collections::operators::ordered_dfs::types::Walk::default(),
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
        };
        Self { store, scratch }
    }
}

impl<S: Tables> FileBuffers<S> {
    /// Lend the selected store's writes without transferring ownership or bypassing word binding.
    ///
    /// ```
    /// use ryo_operators::{FileBuffers, worker_write::interface::WorkerWriteServicePort};
    /// use ryo_table::{worker_tables::interface::WorkerTablesServicePort, table::schema::Shape};
    /// fn prepare<S: WorkerTablesServicePort>(worker: &mut FileBuffers<S>, shape: &Shape) -> S::Prepared {
    ///     worker.writes().prepare(shape)
    /// }
    /// ```
    ///
    /// The worker never exposes a mutable store reference.
    /// ```compile_fail,E0599
    /// use ryo_operators::FileBuffers;
    /// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
    /// fn replace<S: WorkerTablesServicePort>(worker: &mut FileBuffers<S>, other: &mut S) {
    ///     std::mem::swap(worker.as_mut(), other);
    /// }
    /// ```
    ///
    /// A different store cannot be substituted under live worker tables.
    /// ```compile_fail,E0308
    /// use ryo_operators::FileBuffers;
    /// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
    /// fn replace<S: WorkerTablesServicePort>(worker: &mut FileBuffers<S>, other: &mut S) {
    ///     std::mem::swap(worker.writes(), other);
    /// }
    /// ```
    ///
    /// Even with the write port in scope callers cannot rebind a validated fill.
    /// ```compile_fail,E0599
    /// use ryo_operators::{FileBuffers, worker_write::interface::WorkerWriteServicePort};
    /// use ryo_table::{worker_tables::interface::WorkerTablesServicePort, table::types::WordMap};
    /// fn rebind<S: WorkerTablesServicePort>(worker: &mut FileBuffers<S>, slot: &S::Validated, map: WordMap) {
    ///     worker.writes().bind_words(slot, map);
    /// }
    /// ```
    pub fn writes(
        &mut self,
    ) -> impl crate::worker_write::interface::WorkerWriteServicePort<Store = S> + '_ {
        &mut self.store
    }
}

impl<'loan, S: Tables> crate::worker_write::interface::WorkerWriteServicePort for &'loan mut S {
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

/// The observed worker counters, independent of the installed instruments.
pub fn counts<S>(buffers: &FileBuffers<S>) -> RunCounts
where
    S: Tables,
{
    RunCounts {
        nodes_made: buffers.scratch.counts.nodes_made,
        step_runs: buffers.scratch.counts.step_runs,
    }
}
/// Retrieve the current result with a borrowed view; distinguish zero rows from an unrequested node.
pub fn rows<S>(buffers: &FileBuffers<S>, node: PlanNodeId) -> NodeRows<'_, S>
where
    S: Tables,
{
    match stored(buffers, node) {
        NodeTable::Absent => NodeRows::Absent,
        NodeTable::Empty => NodeRows::Empty,
        NodeTable::Materialized(value) => {
            NodeRows::Materialized(buffers.store.read(value.as_ref()))
        }
    }
}
/// Retain a shared handle to the node without copying cells.
pub fn table<S>(buffers: &FileBuffers<S>, node: PlanNodeId) -> NodeTable<S::Table>
where
    S: Tables,
{
    match stored(buffers, node) {
        NodeTable::Absent => NodeTable::Absent,
        NodeTable::Empty => NodeTable::Empty,
        NodeTable::Materialized(value) => NodeTable::Materialized(value.as_ref().clone()),
    }
}
/// Seed the request's memo before any kernel reads this node.
pub fn seed<S>(buffers: &mut FileBuffers<S>, node: PlanNodeId, value: S::Table)
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    clear_known(&mut state.known, &mut state.known_epoch);
    let _replaced = replace_constant(
        &mut buffers.store,
        &mut state.constants,
        node,
        NodeTable::Materialized(TableHandle::Owned(value)),
    );
}
/// Install or switch the active [`FrameColoring`] for file-local frame slots.
/// When an equivalent coloring is already installed, this is a no-op.
pub fn set_coloring<S>(buffers: &mut FileBuffers<S>, coloring: FrameColoring)
where
    S: Tables,
{
    let state = &mut buffers.scratch;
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
    clear_dirty(&mut buffers.store, &mut state.frame, &mut state.frame_dirty);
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
/// Shrink `vec` back to `cap` (clearing first) only when its capacity exceeds `cap`.
#[inline]
fn shrink_vec<T>(vec: &mut Vec<T>, cap: ryo_table::table::types::Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.clear();
        vec.shrink_to(limit);
    }
}

/// Release only file-local rows. Worker allocations below soft caps and request-wide constants survive.
pub fn ended<S>(buffers: &mut FileBuffers<S>)
where
    S: Tables,
{
    use crate::run::constants::{
        SOFT_CAP_FRAME_DIRTY, SOFT_CAP_GRAPH, SOFT_CAP_LINES, SOFT_CAP_NUMBERS,
        SOFT_CAP_SPELLING_BYTES, SOFT_CAP_TEMPORARIES,
    };

    let state = &mut buffers.scratch;
    clear_dirty(&mut buffers.store, &mut state.frame, &mut state.frame_dirty);
    #[cfg(debug_assertions)]
    state.released_nodes.clear();
    state.fills.clear();
    state.empty_fills_mask = crate::run::types::EmptyRelationMask(0);
    state.empty_fills_overflow = crate::run::types::OverflowEpoch(0);
    state.lines.clear();
    shrink_vec(
        &mut state.lines,
        ryo_table::table::types::Count::from(SOFT_CAP_LINES),
    );
    state.spelling.0.clear();
    shrink_vec(
        &mut state.spelling.0,
        ryo_table::table::types::Count::from(SOFT_CAP_SPELLING_BYTES),
    );
    state.numbers.clear();
    shrink_vec(
        &mut state.numbers,
        ryo_table::table::types::Count::from(SOFT_CAP_NUMBERS),
    );
    shrink_vec(
        &mut state.frame_dirty,
        ryo_table::table::types::Count::from(SOFT_CAP_FRAME_DIRTY),
    );
    shrink_vec(
        &mut state.temporaries,
        ryo_table::table::types::Count::from(SOFT_CAP_TEMPORARIES),
    );
    crate::run::concepts::resources::service::clear(&mut state.projected);
    crate::run::concepts::resources::service::shrink_graph_scratch(&mut state.graph);
    let graph_cap = ryo_table::table::types::Count::from(SOFT_CAP_GRAPH);
    shrink_worklist(&mut state.worklist, graph_cap);
    shrink_ordered_dfs(&mut state.ordered_walk, graph_cap);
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
/// Release file-local frame memo, filled relation set, and stop cache without resetting run counters.
pub fn clear_file_memo<S>(buffers: &mut FileBuffers<S>)
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    clear_dirty(&mut buffers.store, &mut state.frame, &mut state.frame_dirty);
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
/// Release request-wide seeded and constant results, plus per-program node bindings.
/// Deduplicated `prepared_shapes` and `shape_index` stay cached across requests.
pub fn request_ended<S>(buffers: &mut FileBuffers<S>)
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    clear_constants(&mut buffers.store, &mut state.constants);
    state.protected.clear();
    state.prepared.clear();
    state.steps.clear();
    if let Some(prefix) = state.prefix.as_deref_mut() {
        crate::run::concepts::prefix::service::clear_request(prefix);
    }
    crate::compare::service::clear_local(&mut state.answers);
}
/// Protect carried nodes before deciding any keyed shortcuts.
pub fn protect<S>(buffers: &mut FileBuffers<S>, nodes: &[PlanNodeId])
where
    S: Tables,
{
    let state = &mut buffers.scratch;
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
                    &mut buffers.store,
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
/// Release file-local node slots whose static final consumer turn has finished.
/// Protected nodes and request-wide constants are preserved.
pub fn release_frame_nodes<S>(buffers: &mut FileBuffers<S>, nodes: &[PlanNodeId])
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    for &node in nodes {
        if state.protected.contains(&node) {
            continue;
        }
        let slot_idx = usize::try_from(frame_slot_of(&state.coloring, &state.protected, node).0)
            .unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get_mut(slot_idx)
            && entry.owner == node
        {
            entry.owner = PlanNodeId::from(u32::MAX);
            if let NodeTable::Materialized(TableHandle::Owned(table)) =
                std::mem::replace(&mut entry.value, NodeTable::Absent)
            {
                buffers.store.release(table);
            }
        }
        #[cfg(debug_assertions)]
        {
            let _inserted = state.released_nodes.insert(node);
        }
    }
}
/// Clear temporary frame slots and cached stop entries for a restricted subgraph without marking
/// those nodes as statically released, leaving all memo slots unpoisoned for later consumers.
pub(crate) fn clear_temporary_subgraph<S>(buffers: &mut FileBuffers<S>, nodes: &[PlanNodeId])
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    for &node in nodes {
        let slot_idx = usize::try_from(frame_slot_of(&state.coloring, &state.protected, node).0)
            .unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get_mut(slot_idx)
            && entry.owner == node
        {
            entry.owner = PlanNodeId::from(u32::MAX);
            if let NodeTable::Materialized(TableHandle::Owned(table)) =
                std::mem::replace(&mut entry.value, NodeTable::Absent)
            {
                buffers.store.release(table);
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
/// Temporarily isolate restricted results; release temporary tables before restoring the normal frame.
pub fn with_restricted_frame<S, R>(
    buffers: &mut FileBuffers<S>,
    visit: impl FnOnce(&mut FileBuffers<S>) -> R,
) -> R
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    let original = std::mem::take(&mut state.frame);
    let original_dirty = std::mem::take(&mut state.frame_dirty);
    #[cfg(debug_assertions)]
    let original_released = std::mem::take(&mut state.released_nodes);
    let known = std::mem::take(&mut state.known);
    let known_epoch = state.known_epoch;
    clear_known(&mut state.known, &mut state.known_epoch);
    let prefix = state.prefix_mut();
    prefix.suspended_depth.0 = prefix.suspended_depth.0.saturating_add(1);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| visit(buffers)));
    let restored = &mut buffers.scratch;
    if let Some(restored_prefix) = restored.prefix.as_deref_mut() {
        restored_prefix.suspended_depth.0 = restored_prefix.suspended_depth.0.saturating_sub(1);
    }
    clear_dirty(
        &mut buffers.store,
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
/// Install the worker's word map only on the first whole bind.
pub fn bind_words<S>(
    buffers: &mut FileBuffers<S>,
    slot: &S::Validated,
    make: impl FnOnce() -> WordMap,
) where
    S: Tables,
{
    if buffers.store.words_bound(slot) == ryo_table::table::types::WordBinding::Unbound {
        buffers.store.bind_words(slot, make());
    }
}
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::types::SlotReplacement;
use instrumentation::Instruments;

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
impl<K, T, I: Instruments> ObservationServicePort for RunService<K, T, I> {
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

impl<K, T, I> RunService<K, T, I> {
    /// Borrow the installed kernel service.
    fn kernels(&self) -> &K {
        &self.kernels
    }

    /// Borrow the installed stop policy.
    fn stops(&self) -> &T {
        &self.stops
    }
}

/// Borrow the installed kernel service from `RunService` for split `impl` blocks.
pub(crate) fn kernels_of<K, T, I>(service: &RunService<K, T, I>) -> &K {
    service.kernels()
}

/// Borrow the installed stop policy from `RunService` for split `impl` blocks.
pub(crate) fn stops_of<K, T, I>(service: &RunService<K, T, I>) -> &T {
    service.stops()
}

/// Borrow the installed instruments from `RunService` for split `impl` blocks.
pub(crate) fn instruments_of<K, T, I>(service: &RunService<K, T, I>) -> &I {
    &service.instruments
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

impl<Owner: ObservationServicePort> crate::run::concepts::evaluate::interface::EvaluateServicePort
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

        let state = &mut buffers.scratch;
        let overwritten = match scope {
            StepScope::CrossFile => {
                replace_constant(&mut buffers.store, &mut state.constants, node, value)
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
                    &mut buffers.store,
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

/// An ordinarily evaluated kernel or a gated-empty step counts as one run; an early stop does not.
pub(crate) fn counted<S>(buffers: &mut FileBuffers<S>, node: PlanNodeId)
where
    S: Tables,
{
    use super::types::Materialization::{Counted, Unseen};
    let state = &mut buffers.scratch;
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

/// Complete this node, releasing the writer immediately when it returned no rows.
pub(crate) fn publish<D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    value: S::Table,
) where
    S: Tables,
{
    if usize::from(run.buffers.store.read(&value).rows()) == 0 {
        run.buffers.store.release(value);
        run.output = NodeTable::Empty;
    } else {
        run.output = NodeTable::Materialized(TableHandle::Owned(value));
    }
}

/// Complete this node from a lazily opened output table, setting `NodeTable::Empty` when `None`.
pub(crate) fn publish_optional<D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    value: Option<S::Table>,
) where
    S: Tables,
{
    match value {
        None => run.output = NodeTable::Empty,
        Some(table) => publish(run, table),
    }
}

/// Shrink oversized DFS scratch buffers back to `cap` at file boundaries; small files do no work.
fn shrink_ordered_dfs(
    walk: &mut crate::operator_catalog::collections::operators::ordered_dfs::types::Walk,
    cap: ryo_table::table::types::Count,
) {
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
fn shrink_worklist(queue: &mut WorkQueue, cap: ryo_table::table::types::Count) {
    let limit = usize::from(cap);
    shrink_vec(&mut queue.roots, cap);
    shrink_vec(&mut queue.edges, cap);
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
