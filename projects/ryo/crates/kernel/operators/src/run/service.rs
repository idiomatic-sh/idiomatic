//! Lifetime and access of a worker's table handles.
use super::interface::{PlanInputs, Resources, RunServicePort};
use super::types::Materialization::{Counted, Unseen};
use super::types::{EmptyRelationMask, OverflowEpoch, SourceSpelling, StopEpoch, WorkerStorage};
use crate::compare::types::AnswerBank;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::schema::GraphScratch;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prepare::types::StepScope;
use crate::prepare::types::{Consumers, EmissionMode, PreparedProgram};
use crate::run::concepts::evaluate::interface::EvaluateServicePort;
use crate::run::concepts::evaluate::service::{
    bound_node, cached_recipe, node_lifetime, output_rows, release_temporaries, store_recipe,
};
use crate::run::concepts::inputs::service as inputs;
use crate::run::concepts::inputs::service::absent_slot_entry;
use crate::run::concepts::inputs::service::{
    fill_and_read_fact, lent_relation, read_filled_fact, read_held, stored,
};
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::constants::{
    SOFT_CAP_FRAME_DIRTY, SOFT_CAP_GRAPH, SOFT_CAP_LINES, SOFT_CAP_NUMBERS,
    SOFT_CAP_SPELLING_BYTES, SOFT_CAP_TEMPORARIES,
};
use crate::run::types::RunPhase;
use crate::run::types::{
    EmptyRelationMask as RunEmptyRelationMask, FileBuffers, FrameColoring, FrameSlot,
    FrameSlotEntry, NodeRows, NodeTable, OverflowEpoch as RunOverflowEpoch, RunCounts, SlotDirty,
    SlotReplacement, StopEpoch as RunStopEpoch, TableHandle,
};
use crate::steps::types::PlanNodeId;
use crate::stops::interface::Stops;
use crate::stops::types::StopAnswer;
use crate::worker_write::interface::WorkerWriteServicePort;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count, PackedColumn, RowCount, WordBinding, WordMap};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;

impl<S: Tables> From<S> for FileBuffers<S> {
    /// Own the store opened on this worker's thread and start with an empty frame and memo.
    fn from(store: S) -> Self {
        let scratch = WorkerStorage {
            frame: Vec::new(),
            frame_dirty: Vec::new(),
            coloring: FrameColoring::Identity,
            #[cfg(debug_assertions)]
            released_nodes: FxHashSet::default(),
            fills: FxHashSet::default(),
            known: Vec::new(),
            known_epoch: StopEpoch(1),
            empty_fills_mask: EmptyRelationMask(0),
            empty_fills_overflow: OverflowEpoch(0),
            constants: BTreeMap::new(),
            protected: FxHashSet::default(),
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
    pub fn writes(&mut self) -> impl WorkerWriteServicePort<Store = S> + '_ {
        &mut self.store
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
    match inputs::stored(buffers, node) {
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
    match inputs::stored(buffers, node) {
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
    inputs::clear_known(&mut state.known, &mut state.known_epoch);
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
    inputs::clear_known(&mut state.known, &mut state.known_epoch);
    if let Some(prefix) = state.prefix.as_deref_mut() {
        crate::prefix::service::clear_file(prefix);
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
fn shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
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
    let state = &mut buffers.scratch;
    clear_dirty(&mut buffers.store, &mut state.frame, &mut state.frame_dirty);
    #[cfg(debug_assertions)]
    state.released_nodes.clear();
    state.fills.clear();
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
    crate::run::concepts::resources::service::clear(&mut state.projected);
    crate::run::concepts::resources::service::shrink_graph_scratch(&mut state.graph);
    let graph_cap = Count::from(SOFT_CAP_GRAPH);
    shrink_worklist(&mut state.worklist, graph_cap);
    shrink_ordered_dfs(&mut state.ordered_walk, graph_cap);
    inputs::clear_known(&mut state.known, &mut state.known_epoch);
    if let Some(prefix) = state.prefix.as_deref_mut() {
        crate::prefix::service::end_file_and_shrink(prefix);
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
    state.empty_fills_mask = RunEmptyRelationMask(0);
    state.empty_fills_overflow = RunOverflowEpoch(0);
    inputs::clear_known(&mut state.known, &mut state.known_epoch);
    if let Some(prefix) = state.prefix.as_deref_mut() {
        crate::prefix::service::clear_file(prefix);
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
        crate::prefix::service::clear_request(prefix);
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
        let old_slot = inputs::frame_slot_of(&state.coloring, &state.protected, node);
        if !state.protected.insert(node) {
            continue;
        }
        let new_slot = inputs::frame_slot_of(&state.coloring, &state.protected, node);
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
        let slot_idx =
            usize::try_from(inputs::frame_slot_of(&state.coloring, &state.protected, node).0)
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
        let slot_idx =
            usize::try_from(inputs::frame_slot_of(&state.coloring, &state.protected, node).0)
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
            known.epoch = RunStopEpoch(0);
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
    inputs::clear_known(&mut state.known, &mut state.known_epoch);
    let prefix = state.prefix_mut();
    prefix.suspended_depth.0 = prefix.suspended_depth.0.saturating_add(1);
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| visit(buffers)));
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
    if buffers.store.words_bound(slot) == WordBinding::Unbound {
        buffers.store.bind_words(slot, make());
    }
}

/// Immutable collaborators shared by every demanded node.
pub(super) struct RunService<K, T, E, I> {
    kernels: K,
    stops: T,
    evaluator: E,
    instruments: I,
}

impl<K, T, E: EvaluateServicePort, I: Instruments> RunService<K, T, E, I> {
    pub(super) fn new(kernels: K, stops: T, evaluator: E, instruments: I) -> Self {
        Self {
            kernels,
            stops,
            evaluator,
            instruments,
        }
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
    constants: &mut BTreeMap<PlanNodeId, NodeTable<TableHandle<S::Table>>>,
) where
    S: Tables,
{
    for (_, node) in std::mem::take(constants) {
        if let NodeTable::Materialized(TableHandle::Owned(value)) = node {
            store.release(value);
        }
    }
}

/// Replace one file-local frame entry at physical `slot` and record it in `dirty` at most once per file.
pub(super) fn replace_frame<S>(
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
pub(super) fn replace_constant<S>(
    store: &mut S,
    constants: &mut BTreeMap<PlanNodeId, NodeTable<TableHandle<S::Table>>>,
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
pub(crate) fn publish<D, S, P, R>(run: &mut Evaluation<'_, D, S, P, R>, value: S::Table)
where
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
    run: &mut Evaluation<'_, D, S, P, R>,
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

/// Build the single `ROWS_OUT` instrumentation count payload.
fn rows_out_count(count: RowCount) -> [MeasurementCount; 1] {
    [MeasurementCount {
        name: crate::run::constants::ROWS_OUT.into(),
        value: u64::try_from(usize::from(count)).unwrap_or(u64::MAX).into(),
    }]
}

/// Finalize a completed kernel evaluation by installing its output and updating run counts.
fn commit_output<D, S, P, R>(
    evaluator: &impl EvaluateServicePort,
    run: Evaluation<'_, D, S, P, R>,
    node: PlanNodeId,
    lifetime: StepScope,
    answer: Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    S: Tables,
{
    answer?;
    if matches!(run.output, NodeTable::Absent) {
        return Err(OperatorFault::NotRun);
    }
    evaluator.install(run.buffers, node, run.output, lifetime);
    counted(run.buffers, node);
    Ok(())
}

/// Maximum cell count (`rows * width.max(1)`) retained until `request_ended` for cross-file
/// single-consumer intermediates so caller-side small-node reuse memos can still inspect them.
const CROSS_FILE_RELEASE_MIN_CELLS: usize = 128;

/// Release materialized single-consumer intermediate tables whose sole consumer is `node` (and
/// which are not protected) once `node` has completed and dropped its frame readers.
///
/// In `RunPhase::File(_)` only file-local intermediates (`StepScope::PerFile`) are released from
/// `state.frame`; request-wide constants stay alive across files. In `RunPhase::AfterLastFile(_)`
/// all evaluated nodes reside in `state.constants`, so unprotected owned single-consumer
/// intermediates larger than `CROSS_FILE_RELEASE_MIN_CELLS` are released promptly instead of
/// accumulating until `request_ended`, while tiny tables (`<= 128` cells) remain available for
/// request-end reuse memoization.
fn release_single_consumers<S>(
    program: &PreparedProgram,
    node: PlanNodeId,
    phase: &RunPhase<'_>,
    buffers: &mut FileBuffers<S>,
) where
    S: Tables,
{
    if program.as_ref().emission != EmissionMode::Declared {
        return;
    }
    let Ok(bound) = bound_node(program, node) else {
        return;
    };
    let cross_file = matches!(phase, RunPhase::AfterLastFile(_));
    let state = &mut buffers.scratch;
    for &input in &bound.inputs {
        if input == node || state.protected.contains(&input) {
            continue;
        }
        let ordinal = crate::prepare::concepts::demands::service::plan_index(input).0;
        let Some(producer) = program.as_ref().nodes.get(ordinal) else {
            continue;
        };
        if producer.consumers != Consumers::Single {
            continue;
        }
        if cross_file {
            let should_release = match state.constants.get(&input) {
                Some(NodeTable::Materialized(TableHandle::Owned(table))) => {
                    let reader = buffers.store.read(table);
                    usize::from(reader.rows()).saturating_mul(usize::from(reader.width()).max(1))
                        > CROSS_FILE_RELEASE_MIN_CELLS
                }
                _ => false,
            };
            if should_release
                && let Some(NodeTable::Materialized(TableHandle::Owned(table))) =
                    state.constants.remove(&input)
            {
                buffers.store.release(table);
            }
            continue;
        }
        if producer.lifetime != StepScope::PerFile {
            continue;
        }
        let slot_idx = usize::try_from(
            crate::run::concepts::inputs::service::frame_slot_of(
                &state.coloring,
                &state.protected,
                input,
            )
            .0,
        )
        .unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get_mut(slot_idx)
            && entry.owner == input
            && matches!(entry.value, NodeTable::Materialized(_))
            && let NodeTable::Materialized(handle) =
                std::mem::replace(&mut entry.value, NodeTable::Absent)
        {
            entry.owner = PlanNodeId::from(u32::MAX);
            if let TableHandle::Owned(table) = handle {
                buffers.store.release(table);
            }
        }
    }
}

/// Count materialized output rows after an evaluation attempt for run-level instrumentation.
fn published_rows<S>(
    buffers: &FileBuffers<S>,
    node: PlanNodeId,
    outcome: &Result<(), OperatorFault>,
) -> RowCount
where
    S: Tables,
{
    match (outcome.is_ok(), rows(buffers, node)) {
        (true, NodeRows::Materialized(reader)) => reader.rows(),
        _ => 0.into(),
    }
}

/// Evaluate one demanded node inside `RunServicePort::run` or `RunServicePort::as_of_excluding`.
macro_rules! evaluate_demanded {
    ($self:expr, $program:expr, $node:expr, $buffers:expr, $inputs:expr, $resources:expr, $excluded:expr) => {{
        let excluded: Option<&[CellWord]> = $excluded;
        let start = $self.instruments.enter(crate::run::constants::RUN.into());
        let mark = Count::from($buffers.scratch.temporaries.len());
        let mut evaluated = false;
        let outcome = (|| -> Result<(), OperatorFault> {
            if excluded.is_none() && !matches!(stored($buffers, $node), NodeTable::Absent) {
                return Ok(());
            }
            evaluated = true;
            let bound = bound_node($program, $node).map_err(|_err| OperatorFault::NotRun)?;
            let lifetime = node_lifetime(bound, &$inputs.phase());
            if let Some(fault) = &bound.fault {
                return Err(fault.clone());
            }
            if $self
                .stops
                .stopped($program, $node, $buffers, $inputs, $resources)
                == StopAnswer::Empty
            {
                $self
                    .evaluator
                    .install($buffers, $node, NodeTable::Empty, lifetime);
                return Ok(());
            }
            if excluded.is_none()
                && let Some(output) = $self
                    .stops
                    .prefix()
                    .try_materialize($program, $node, $buffers, $inputs, $resources)?
            {
                let output = match output {
                    NodeTable::Materialized(table) => {
                        NodeTable::Materialized(TableHandle::Owned(table))
                    }
                    NodeTable::Empty => NodeTable::Empty,
                    NodeTable::Absent => NodeTable::Absent,
                };
                $self.evaluator.install($buffers, $node, output, lifetime);
                counted($buffers, $node);
                return Ok(());
            }
            let frame_slots = [const { std::cell::OnceCell::new() }; 2];
            let primary_reader = if let Some(producer) =
                crate::stops::service::frame_gate($program, $node)
            {
                let reader = if let Some(source) =
                    lent_relation($program, producer, $buffers, &$inputs.phase())
                {
                    if $buffers.scratch.fills.contains(&source.relation) {
                        read_filled_fact($buffers, $inputs, source, &frame_slots[0])?
                    } else {
                        let fill = $self.instruments.enter(crate::run::constants::FILL.into());
                        let filled = fill_and_read_fact(
                            $buffers,
                            $inputs,
                            $resources,
                            source,
                            &frame_slots[0],
                        );
                        let rows_filled = filled.as_ref().map_or(
                            RowCount::from(0),
                            ryo_table::stored_read::interface::StoredReadServicePort::rows,
                        );
                        $self.instruments.leave(fill, &rows_out_count(rows_filled));
                        filled?
                    }
                } else {
                    $self.run($program, producer, $buffers, $inputs, $resources)?;
                    match table($buffers, producer) {
                        NodeTable::Empty => {
                            $self
                                .evaluator
                                .install($buffers, $node, NodeTable::Empty, lifetime);
                            counted($buffers, $node);
                            return Ok(());
                        }
                        NodeTable::Absent => return Err(OperatorFault::NotRun),
                        NodeTable::Materialized(tbl) => {
                            read_held(&$buffers.store, &frame_slots[0], tbl)?
                        }
                    }
                };
                if usize::from(reader.rows()) == 0 {
                    $self
                        .evaluator
                        .install($buffers, $node, NodeTable::Empty, lifetime);
                    counted($buffers, $node);
                    return Ok(());
                }
                Some(reader)
            } else {
                None
            };
            let step = if let Some(found) = cached_recipe($buffers, $node, bound) {
                found
            } else {
                let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
                let built = $self.kernels.prepare(
                    $program,
                    $node,
                    &shapes,
                    $inputs.kind_words(),
                    $resources.symbols(),
                )?;
                store_recipe($buffers, $node, bound, built)?
            };
            let kernel_start = $self.instruments.enter(
                crate::run::types::OperatorsPoint::Kernel(step.as_ref().as_ref().name).into(),
            );
            let mut run =
                crate::kernels::types::KernelRun::from(crate::kernels::types::Evaluation {
                    driver: $self,
                    program: $program,
                    node: $node,
                    buffers: $buffers,
                    inputs: $inputs,
                    resources: $resources,
                    excluded,
                    frame_slots: &frame_slots,
                    primary_reader,
                    rows_in: 0_u64.into(),
                    output: NodeTable::Absent,
                });
            let answer = $self.kernels.kernel(&step, &mut run);
            let run = crate::kernels::types::Evaluation::from(run);
            let rows_out = output_rows(run.buffers, &run.output);
            $self.instruments.leave(
                kernel_start,
                &[
                    MeasurementCount {
                        name: crate::run::constants::ROWS_IN.into(),
                        value: run.rows_in,
                    },
                    rows_out_count(rows_out)[0],
                ],
            );
            commit_output(&$self.evaluator, run, $node, lifetime, answer)
        })();
        release_temporaries($buffers, mark);
        if evaluated && excluded.is_none() && outcome.is_ok() {
            let phase = $inputs.phase();
            release_single_consumers($program, $node, &phase, $buffers);
        }
        let count = published_rows($buffers, $node, &outcome);
        $self.instruments.leave(start, &rows_out_count(count));
        outcome
    }};
}

impl<Store, K, T, E, I> RunServicePort<Store> for RunService<K, T, E, I>
where
    Store: Tables,
    K: KernelsServicePort<Store>,
    T: Stops<Store>,
    E: EvaluateServicePort + Sync,
    I: Instruments,
{
    type Prefix = T::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.stops.prefix()
    }
    fn run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<Store>,
        inputs: &mut impl PlanInputs<Store>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        evaluate_demanded!(self, program, node, buffers, inputs, resources, None)
    }

    fn as_of_excluding(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        buffers: &mut FileBuffers<Store>,
        inputs: &mut impl PlanInputs<Store>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        if !matches!(
            crate::prepare::service::call(program, node),
            crate::operator_catalog::types::OperatorCall::AsOf(_)
        ) {
            return Err(OperatorFault::WrongOperation);
        }
        evaluate_demanded!(
            self,
            program,
            node,
            buffers,
            inputs,
            resources,
            Some(excluded_files)
        )
    }
}
