//! Lifetime and access of a worker's table handles.
use super::concepts::file_run::interface::FileRunServicePort;
use super::interface::RunServicePort;
use super::schema::FrameLoan;
use super::types::{EmptyRelationMask, OverflowEpoch, SourceSpelling, StopEpoch, WorkerStorage};
use super::types::{NativeExtent, PrefixPassInput};
use crate::compare::types::AnswerBank;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::schema::GraphScratch;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort as _;
use crate::run::concepts::inputs::service as inputs;
use crate::run::concepts::inputs::service::absent_slot_entry;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::constants::{
    SOFT_CAP_FRAME_DIRTY, SOFT_CAP_GRAPH, SOFT_CAP_GRAPH_ADJ, SOFT_CAP_GRAPH_EDGES, SOFT_CAP_LINES,
    SOFT_CAP_NUMBERS, SOFT_CAP_SPELLING_BYTES, SOFT_CAP_TEMPORARIES,
};
use crate::run::types::OperatorsPoint;
use crate::run::types::{
    EmptyRelationMask as RunEmptyRelationMask, FileBuffers, FrameColoring, NodeRows, NodeTable,
    OverflowEpoch as RunOverflowEpoch, RunCounts, TableHandle,
};
use crate::run_driver::concepts::demand::interface::DemandServicePort as _;
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::types::PlanNodeId;
use crate::steps::types::RelationInput;
use crate::stops::types::StopAnswer;
use crate::worker_frame::interface::WorkerFrameServicePort;
use crate::worker_write::interface::WorkerWriteServicePort;
use instrumentation::Instruments;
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

impl<'a, S: Tables> From<&'a FileBuffers<S>> for FrameLoan<&'a FileBuffers<S>> {
    fn from(frame: &'a FileBuffers<S>) -> Self {
        Self(frame)
    }
}

impl<'a, S: Tables> From<&'a mut FileBuffers<S>> for FrameLoan<&'a mut FileBuffers<S>> {
    fn from(frame: &'a mut FileBuffers<S>) -> Self {
        Self(frame)
    }
}

impl<S: Tables, F> WorkerFrameServicePort<S> for F
where
    for<'a> FrameLoan<&'a FileBuffers<S>>: From<&'a F>,
    for<'a> FrameLoan<&'a mut FileBuffers<S>>: From<&'a mut F>,
{
    fn writes<'loan>(&'loan mut self) -> impl WorkerWriteServicePort<Store = S> + 'loan
    where
        S: 'loan,
    {
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
        &mut frame.store
    }
    fn counts(&self) -> RunCounts {
        let FrameLoan(frame): FrameLoan<&FileBuffers<S>> = self.into();
        RunCounts {
            nodes_made: frame.scratch.counts.nodes_made,
            step_runs: frame.scratch.counts.step_runs,
        }
    }
    fn rows(&self, node: PlanNodeId) -> NodeRows<'_, S> {
        let FrameLoan(frame): FrameLoan<&FileBuffers<S>> = self.into();
        match inputs::stored(&frame.scratch, node) {
            NodeTable::Absent => NodeRows::Absent,
            NodeTable::Empty => NodeRows::Empty,
            NodeTable::Materialized(value) => {
                NodeRows::Materialized(frame.store.read(value.as_ref()))
            }
        }
    }
    fn table(&self, node: PlanNodeId) -> NodeTable<S::Table> {
        let FrameLoan(frame): FrameLoan<&FileBuffers<S>> = self.into();
        match inputs::stored(&frame.scratch, node) {
            NodeTable::Absent => NodeTable::Absent,
            NodeTable::Empty => NodeTable::Empty,
            NodeTable::Materialized(value) => NodeTable::Materialized(value.as_ref().clone()),
        }
    }
    fn seed(&mut self, node: PlanNodeId, value: S::Table) {
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
        let state = &mut frame.scratch;
        inputs::clear_known(&mut state.known, &mut state.known_epoch);
        let _replaced = frame.store.replace_constant(
            state,
            node,
            NodeTable::Materialized(TableHandle::Owned(value)),
        );
    }
    fn set_coloring(&mut self, coloring: FrameColoring) {
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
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
        frame.store.clear_dirty(state);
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
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
        let state = &mut frame.scratch;
        frame.store.clear_dirty(state);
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
        state.projected.clear();
        shrink_graph_scratch(&mut state.graph);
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
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
        let state = &mut frame.scratch;
        frame.store.clear_dirty(state);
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
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
        let state = &mut frame.scratch;
        frame.store.clear_constants(state);
        state.protected.clear();
        state.prepared.clear();
        state.steps.clear();
        if let Some(prefix) = state.prefix.as_deref_mut() {
            crate::prefix::service::clear_request(prefix);
        }
        crate::compare::service::clear_local(&mut state.answers);
    }
    fn protect(&mut self, nodes: &[PlanNodeId]) {
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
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
                    let _replaced = frame.store.replace_frame(state, new_slot, node, moved);
                }
            }
        }
    }
    fn release_frame_nodes(&mut self, nodes: &[PlanNodeId]) {
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
        let state = &mut frame.scratch;
        for &node in nodes {
            if state.protected.contains(&node) {
                continue;
            }
            frame.store.release_frame_slot(state, node);
            #[cfg(debug_assertions)]
            {
                let _inserted = state.released_nodes.insert(node);
            }
        }
    }
    fn with_restricted_frame<R>(&mut self, visit: impl FnOnce(&mut Self) -> R) -> R {
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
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
        let FrameLoan(active): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
        let restored = &mut active.scratch;
        if let Some(restored_prefix) = restored.prefix.as_deref_mut() {
            restored_prefix.suspended_depth.0 = restored_prefix.suspended_depth.0.saturating_sub(1);
        }
        active.store.clear_dirty(restored);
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
        let FrameLoan(frame): FrameLoan<&mut FileBuffers<S>> = (&mut *self).into();
        if frame.store.words_bound(slot) == WordBinding::Unbound {
            frame.store.bind_words(slot, make());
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
pub(super) struct RunService<D, S: Tables, I> {
    /// Shared producer evaluation logic.
    driver: D,
    /// External requests are measured separately from recursive node demands.
    instruments: I,
    /// Frame and table handles for this worker only.
    frame: FileBuffers<S>,
}
impl<D, S: Tables, I: Instruments> RunService<D, S, I> {
    /// Install all dependencies before accepting any program.
    pub(super) fn new(driver: D, store: S, instruments: I) -> Self {
        Self {
            driver,
            instruments,
            frame: FileBuffers::from(store),
        }
    }
}
impl<D, S: Tables, I> AsRef<S> for RunService<D, S, I> {
    fn as_ref(&self) -> &S {
        self.frame.as_ref()
    }
}
impl<'a, D, S: Tables, I> From<&'a RunService<D, S, I>> for FrameLoan<&'a FileBuffers<S>> {
    fn from(worker: &'a RunService<D, S, I>) -> Self {
        Self(&worker.frame)
    }
}
impl<'a, D, S: Tables, I> From<&'a mut RunService<D, S, I>> for FrameLoan<&'a mut FileBuffers<S>> {
    fn from(worker: &'a mut RunService<D, S, I>) -> Self {
        Self(&mut worker.frame)
    }
}
impl<D, S, I: Instruments> RunServicePort<S> for RunService<D, S, I>
where
    S: Tables,
    D: RunDriverServicePort<S>,
{
    type Prefix = D::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.driver.prefix()
    }
    type File<'a, P, R>
        = FileRunService<'a, D, S, I, P, R>
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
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
    #[cfg(test)]
    fn frame(&self) -> &FileBuffers<S> {
        &self.frame
    }
    #[cfg(test)]
    fn frame_mut(&mut self) -> &mut FileBuffers<S> {
        &mut self.frame
    }
    #[cfg(test)]
    fn split_frame(&mut self) -> (&impl RunDriverServicePort<S>, &mut FileBuffers<S>) {
        (&self.driver, &mut self.frame)
    }
}

/// Shrink oversized graph scratch buffers back to soft caps at file boundaries.
fn shrink_graph_scratch(graph: &mut GraphScratch) {
    let edge_cap = Count::from(SOFT_CAP_GRAPH_EDGES);
    let graph_cap = Count::from(SOFT_CAP_GRAPH);
    let adj_cap = Count::from(SOFT_CAP_GRAPH_ADJ);

    if graph.edges.groups.groups.capacity() > SOFT_CAP_GRAPH_EDGES {
        graph.edges.groups.groups.clear();
        graph
            .edges
            .groups
            .groups
            .shrink_to(SOFT_CAP_GRAPH_EDGES, |entry| entry.hash.0);
    }
    if graph.edges.starts.capacity() > SOFT_CAP_GRAPH_EDGES {
        graph.edges.starts.clear();
        graph.edges.starts.shrink_to(SOFT_CAP_GRAPH_EDGES);
    }
    shrink_vec(&mut graph.edges.start_order, edge_cap);
    if graph.edges.outgoing.capacity() > SOFT_CAP_GRAPH_EDGES {
        graph.edges.outgoing.clear();
        graph.edges.outgoing.shrink_to(SOFT_CAP_GRAPH_EDGES);
    } else {
        for list in &mut graph.edges.outgoing {
            shrink_vec(list, adj_cap);
        }
    }
    if graph.edges.fixed.capacity() > SOFT_CAP_GRAPH_EDGES {
        graph.edges.fixed.clear();
        graph.edges.fixed.shrink_to(SOFT_CAP_GRAPH_EDGES);
    }
    shrink_vec(&mut graph.walk.stack, graph_cap);
    if graph.walk.visited.capacity() > SOFT_CAP_GRAPH {
        graph.walk.visited.clear();
        graph.walk.visited.shrink_to(SOFT_CAP_GRAPH);
    }
    shrink_vec(&mut graph.walk.touched, graph_cap);
    shrink_vec(&mut graph.walk.found, graph_cap);
    if graph.runs.capacity() > SOFT_CAP_GRAPH {
        graph.runs.clear();
        graph.runs.shrink_to(SOFT_CAP_GRAPH);
    }
    shrink_vec(&mut graph.reached_rows, graph_cap);

    let comp = &mut graph.components;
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

/// An exclusive loan of a reusable worker and the ports of the current file.
pub(super) struct FileRunService<'a, D, S: Tables, I, P, R> {
    /// Configured worker, including its recorder and producer policy.
    worker: &'a mut RunService<D, S, I>,
    /// Input relations available for this evaluation.
    inputs: &'a mut P,
    /// File-local symbol and rendering providers.
    resources: &'a mut R,
}
impl<'a, D, S: Tables, I, P, R> From<(&'a mut RunService<D, S, I>, &'a mut P, &'a mut R)>
    for FileRunService<'a, D, S, I, P, R>
{
    fn from(
        (worker, inputs, resources): (&'a mut RunService<D, S, I>, &'a mut P, &'a mut R),
    ) -> Self {
        Self {
            worker,
            inputs,
            resources,
        }
    }
}
impl<D, S: Tables, I: Instruments, P, R> FileRunServicePort for FileRunService<'_, D, S, I, P, R>
where
    D: RunDriverServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    type Table = S::Table;
    fn run(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Result<(), OperatorFault> {
        let start = self
            .worker
            .instruments
            .enter(OperatorsPoint::WorkerRun.into());
        let answer = D::Demand::from((
            &self.worker.driver,
            &mut self.worker.frame,
            &mut *self.inputs,
            &mut *self.resources,
        ))
        .run(program, node);
        self.worker.instruments.leave(start, &[]);
        answer
    }
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
    ) -> Result<(), OperatorFault> {
        D::Demand::from((
            &self.worker.driver,
            &mut self.worker.frame,
            &mut *self.inputs,
            &mut *self.resources,
        ))
        .as_of_excluding(program, node, excluded_files)
    }
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer {
        D::Demand::from((
            &self.worker.driver,
            &mut self.worker.frame,
            &mut *self.inputs,
            &mut *self.resources,
        ))
        .stopped(program, node)
    }
    fn is_known_empty(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence {
        self.worker.driver.prefix().is_known_empty(
            program,
            node,
            &mut self.worker.frame.scratch,
            self.inputs,
            self.resources,
        )
    }
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<NodeTable<S::Table>, OperatorFault> {
        Ok(self
            .worker
            .driver
            .prefix()
            .try_materialize(
                program,
                node,
                &mut self.worker.frame,
                self.inputs,
                self.resources,
            )?
            .unwrap_or(NodeTable::Absent))
    }
}
