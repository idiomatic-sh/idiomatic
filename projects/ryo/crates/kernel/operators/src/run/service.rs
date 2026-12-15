//! Lifetime and access of a worker's table handles.
use super::interface::{
    FrameAccess as _, FrameAccountingServicePort, PlanInputs, Resources, RunServicePort,
    WorkerFrameServicePort,
};
use super::interface::{FrameOwner, RunOwner};
use super::types::FrameKey;
use super::types::Materialization::{Counted, Unseen};
use super::types::{EmptyRelationMask, OverflowEpoch, SourceSpelling, StopEpoch, WorkerStorage};
use super::types::{NativeExtent, PrefixPassInput};
use crate::compare::types::AnswerBank;
use crate::kernels::schema::GraphScratch;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::evaluate::service as evaluate;
use crate::run::concepts::inputs::service as inputs;
use crate::run::concepts::inputs::service::absent_slot_entry;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use crate::run::constants::{
    SOFT_CAP_FRAME_DIRTY, SOFT_CAP_GRAPH, SOFT_CAP_LINES, SOFT_CAP_NUMBERS,
    SOFT_CAP_SPELLING_BYTES, SOFT_CAP_TEMPORARIES,
};
use crate::run::types::{
    EmptyRelationMask as RunEmptyRelationMask, FileBuffers, FrameColoring, FrameSlot,
    FrameSlotEntry, NodeRows, NodeTable, OverflowEpoch as RunOverflowEpoch, RunCounts, SlotDirty,
    StopEpoch as RunStopEpoch, TableHandle,
};
use crate::steps::types::PlanNodeId;
use crate::steps::types::RelationInput;
use crate::stops::types::StopAnswer;
use crate::worker_write::interface::WorkerWriteServicePort;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count, PackedColumn, RowCount, WordBinding, WordMap};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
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

impl<S: Tables, F: FrameOwner<S>> WorkerFrameServicePort<S> for F {
    fn writes<'loan>(&'loan mut self) -> impl WorkerWriteServicePort<Store = S> + 'loan
    where
        S: 'loan,
    {
        let frame = self.frame_mut();
        &mut frame.store
    }
    fn counts(&self) -> RunCounts {
        let frame = self.frame();
        RunCounts {
            nodes_made: frame.scratch.counts.nodes_made,
            step_runs: frame.scratch.counts.step_runs,
        }
    }
    fn rows(&self, node: PlanNodeId) -> NodeRows<'_, S> {
        let frame = self.frame();
        match inputs::stored(&frame.scratch, node) {
            NodeTable::Absent => NodeRows::Absent,
            NodeTable::Empty => NodeRows::Empty,
            NodeTable::Materialized(value) => {
                NodeRows::Materialized(frame.store.read(value.as_ref()))
            }
        }
    }
    fn table(&self, node: PlanNodeId) -> NodeTable<S::Table> {
        let frame = self.frame();
        match inputs::stored(&frame.scratch, node) {
            NodeTable::Absent => NodeTable::Absent,
            NodeTable::Empty => NodeTable::Empty,
            NodeTable::Materialized(value) => NodeTable::Materialized(value.as_ref().clone()),
        }
    }
    fn seed(&mut self, node: PlanNodeId, value: S::Table) {
        let frame = self.frame_mut();
        let state = &mut frame.scratch;
        inputs::clear_known(&mut state.known, &mut state.known_epoch);
        let _replaced = evaluate::replace_constant(
            &mut frame.store,
            &mut state.constants,
            node,
            NodeTable::Materialized(TableHandle::Owned(value)),
        );
    }
    fn set_coloring(&mut self, coloring: FrameColoring) {
        let frame = self.frame_mut();
        let state = &mut frame.scratch;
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
        clear_dirty(&mut frame.store, &mut state.frame, &mut state.frame_dirty);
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
    fn ended(&mut self) {
        let frame = self.frame_mut();
        let state = &mut frame.scratch;
        clear_dirty(&mut frame.store, &mut state.frame, &mut state.frame_dirty);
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
    fn clear_file_memo(&mut self) {
        let frame = self.frame_mut();
        let state = &mut frame.scratch;
        clear_dirty(&mut frame.store, &mut state.frame, &mut state.frame_dirty);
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
    fn request_ended(&mut self) {
        let frame = self.frame_mut();
        let state = &mut frame.scratch;
        clear_constants(&mut frame.store, &mut state.constants);
        state.protected.clear();
        state.prepared.clear();
        state.steps.clear();
        if let Some(prefix) = state.prefix.as_deref_mut() {
            crate::prefix::service::clear_request(prefix);
        }
        crate::compare::service::clear_local(&mut state.answers);
    }
    fn protect(&mut self, nodes: &[PlanNodeId]) {
        let frame = self.frame_mut();
        let state = &mut frame.scratch;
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
                    let _replaced = evaluate::replace_frame(
                        &mut frame.store,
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
        let frame = self.frame_mut();
        let state = &mut frame.scratch;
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
                    frame.store.release(table);
                }
            }
            #[cfg(debug_assertions)]
            {
                let _inserted = state.released_nodes.insert(node);
            }
        }
    }
    fn with_restricted_frame<R>(&mut self, visit: impl FnOnce(&mut Self) -> R) -> R {
        let frame = self.frame_mut();
        let state = &mut frame.scratch;
        let original = std::mem::take(&mut state.frame);
        let original_dirty = std::mem::take(&mut state.frame_dirty);
        #[cfg(debug_assertions)]
        let original_released = std::mem::take(&mut state.released_nodes);
        let known = std::mem::take(&mut state.known);
        let known_epoch = state.known_epoch;
        inputs::clear_known(&mut state.known, &mut state.known_epoch);
        let prefix = state.prefix_mut();
        prefix.suspended_depth.0 = prefix.suspended_depth.0.saturating_add(1);
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| visit(self)));
        let active = self.frame_mut();
        let restored = &mut active.scratch;
        if let Some(restored_prefix) = restored.prefix.as_deref_mut() {
            restored_prefix.suspended_depth.0 = restored_prefix.suspended_depth.0.saturating_sub(1);
        }
        clear_dirty(
            &mut active.store,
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
    fn bind_words(&mut self, slot: &S::Validated, make: impl FnOnce() -> WordMap) {
        let frame = self.frame_mut();
        if frame.store.words_bound(slot) == WordBinding::Unbound {
            frame.store.bind_words(slot, make());
        }
    }
}

impl<S: Tables> FrameAccountingServicePort for FileBuffers<S> {
    fn counted(&mut self, node: PlanNodeId) {
        let state = &mut self.scratch;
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
    fn clear_temporary_subgraph(&mut self, nodes: &[PlanNodeId]) {
        let state = &mut self.scratch;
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
                    self.store.release(table);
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

impl<S: Tables> FrameOwner<S> for FileBuffers<S> {
    fn inspect(&self, _key: FrameKey) -> &FileBuffers<S> {
        self
    }
    fn borrow_frame(&mut self, _key: FrameKey) -> &mut FileBuffers<S> {
        self
    }
}

/// One worker owns the store, its frame state and the immutable producer policy.
pub(super) struct RunService<D, S: Tables> {
    /// Shared producer evaluation logic.
    driver: D,
    /// Frame and table handles for this worker only.
    frame: FileBuffers<S>,
}
impl<D, S: Tables> RunService<D, S> {
    /// Install all dependencies before accepting any program.
    pub(super) fn new(driver: D, store: S) -> Self {
        Self {
            driver,
            frame: FileBuffers::from(store),
        }
    }
}
impl<D, S: Tables> AsRef<S> for RunService<D, S> {
    fn as_ref(&self) -> &S {
        self.frame.as_ref()
    }
}
impl<D, S: Tables> FrameOwner<S> for RunService<D, S> {
    fn inspect(&self, _key: FrameKey) -> &FileBuffers<S> {
        &self.frame
    }
    fn borrow_frame(&mut self, _key: FrameKey) -> &mut FileBuffers<S> {
        &mut self.frame
    }
}
impl<D, S> RunOwner<S> for RunService<D, S>
where
    S: Tables,
    D: RunDriverServicePort<S>,
{
    fn execution(
        &mut self,
        _key: FrameKey,
    ) -> (&impl RunDriverServicePort<S>, &mut FileBuffers<S>) {
        (&self.driver, &mut self.frame)
    }
}
impl<D, S> RunServicePort<S> for RunService<D, S>
where
    S: Tables,
    D: RunDriverServicePort<S>,
{
    type Prefix = D::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.driver.prefix()
    }
    fn run(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        let (driver, frame) = self.split_frame();
        driver.run(program, node, frame, inputs, resources)
    }
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        self.driver.as_of_excluding(
            program,
            node,
            excluded_files,
            &mut self.frame,
            inputs,
            resources,
        )
    }
    fn stopped<P, R>(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &mut P,
        resources: &mut R,
    ) -> StopAnswer
    where
        P: PlanInputs<S>,
        R: Resources,
    {
        self.driver
            .stopped(program, node, &mut self.frame, inputs, resources)
    }
    fn begin_active_selection(&mut self) {
        self.driver
            .prefix()
            .begin_active_selection(&mut self.frame.scratch);
    }
    fn activate_root(&mut self, program: &PreparedProgram, root: PlanNodeId) {
        self.driver
            .prefix()
            .activate_root(&mut self.frame.scratch, program, root);
    }
    fn execute_active_pass(
        &mut self,
        program: &PreparedProgram,
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
    ) {
        self.driver.prefix().execute_active_pass(
            program,
            input,
            resolve_extent,
            &mut self.frame.scratch,
        );
    }
    fn run_prefix_pass(
        &mut self,
        program: &PreparedProgram,
        active_nodes: &[PlanNodeId],
        input: &PrefixPassInput<'_>,
        resolve_extent: impl FnMut(RelationInput) -> NativeExtent,
    ) {
        self.driver.prefix().run_prefix_pass(
            program,
            active_nodes,
            input,
            resolve_extent,
            &mut self.frame.scratch,
        );
    }
    fn is_known_empty(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Presence {
        self.driver.prefix().is_known_empty(
            program,
            node,
            &mut self.frame.scratch,
            inputs,
            resources,
        )
    }
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<Option<NodeTable<S::Table>>, OperatorFault> {
        self.driver
            .prefix()
            .try_materialize(program, node, &mut self.frame, inputs, resources)
    }
}
