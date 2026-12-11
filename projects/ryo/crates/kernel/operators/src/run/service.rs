//! Lifetime and access of a worker's table handles.
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::prepare::types::{PlanNodeId, StepScope};
use crate::run::concepts::inputs::service::stored;
use crate::run::types::{FileBuffers, NodeRows, NodeTable, RunCounts, TableHandle};

use ryo_table::{
    CellWord, PackTables, PackedColumn, PopulationEquality, RowCount, Shape, StoreFactory,
    StoredRead, TableColumns, TableError, Tables, WordMap, WorkerShare,
};
/// Create the store on its owner's thread with empty frame and request memo.
// ignore: idiomatic.arch/no-collaborator-params - free-function constructor for FileBuffers<S> at worker startup (returns FileBuffers<S>, not Self, and borrows StoreFactory rather than moving it; FileBuffers lives in types.rs where inherent impls are disallowed)
pub fn open<S>(store_factory: &impl StoreFactory<Store = S>, share: WorkerShare) -> FileBuffers<S>
where
    S: Tables,
{
    worker(store_factory.worker(share))
}
/// The observed worker counters, independent of the installed instruments.
pub fn counts<S>(buffers: &FileBuffers<S>) -> RunCounts
where
    S: Tables,
{
    RunCounts {
        nodes_made: buffers.as_ref().counts.nodes_made,
        step_runs: buffers.as_ref().counts.step_runs,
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
            NodeRows::Materialized(buffers.as_ref().store.read(value.as_ref()))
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
    let state = buffers.as_mut();
    crate::run::concepts::inputs::service::clear_known(&mut state.known, &mut state.known_epoch);
    let _replaced = replace(
        &mut state.store,
        &mut state.constants,
        node,
        NodeTable::Materialized(TableHandle::Owned(value)),
    );
}
/// Release only file-local rows. Worker allocations and request-wide constants survive.
pub fn ended<S>(buffers: &mut FileBuffers<S>)
where
    S: Tables,
{
    let state = buffers.as_mut();
    clear_dirty(&mut state.store, &mut state.frame, &mut state.frame_dirty);
    state.fills.clear();
    state.lines.clear();
    crate::run::concepts::inputs::service::clear_known(&mut state.known, &mut state.known_epoch);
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
    let state = buffers.as_mut();
    clear_dirty(&mut state.store, &mut state.frame, &mut state.frame_dirty);
    state.fills.clear();
    crate::run::concepts::inputs::service::clear_known(&mut state.known, &mut state.known_epoch);
}
/// Release request-wide seeded and constant results.
pub fn request_ended<S>(buffers: &mut FileBuffers<S>)
where
    S: Tables,
{
    let state = buffers.as_mut();
    clear(&mut state.store, &mut state.constants);
    state.protected.clear();
    crate::compare::service::clear_local(&mut state.answers);
}
/// Protect carried nodes before deciding any keyed shortcuts.
pub fn protect<S>(buffers: &mut FileBuffers<S>, nodes: &[PlanNodeId])
where
    S: Tables,
{
    let state = buffers.as_mut();
    for node in nodes {
        let ordinal = crate::prepare::concepts::demands::service::plan_index(*node).0;
        if let Some(protected) = state.protected.get_mut(ordinal) {
            *protected = super::types::Retention::Complete;
        } else {
            state
                .protected
                .resize(ordinal, super::types::Retention::Unrestricted);
            state.protected.push(super::types::Retention::Complete);
        }
    }
}
/// Release materialized file-local node tables whose static final consumer turn has finished.
/// Protected nodes, empty markers, and request-wide constants are preserved.
pub fn release_frame_nodes<S>(buffers: &mut FileBuffers<S>, nodes: &[PlanNodeId])
where
    S: Tables,
{
    let state = buffers.as_mut();
    for &node in nodes {
        let ordinal = crate::prepare::concepts::demands::service::plan_index(node).0;
        if state.protected.get(ordinal) == Some(&super::types::Retention::Complete) {
            continue;
        }
        if let Some(slot) = state.frame.get_mut(ordinal)
            && matches!(slot, NodeTable::Materialized(_))
            && let NodeTable::Materialized(handle) = std::mem::replace(slot, NodeTable::Absent)
            && let TableHandle::Owned(table) = handle
        {
            state.store.release(table);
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
    let state = buffers.as_mut();
    let original = std::mem::take(&mut state.frame);
    let original_dirty = std::mem::take(&mut state.frame_dirty);
    let known = std::mem::take(&mut state.known);
    let known_epoch = state.known_epoch;
    crate::run::concepts::inputs::service::clear_known(&mut state.known, &mut state.known_epoch);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| visit(buffers)));
    let restored = buffers.as_mut();
    clear_dirty(
        &mut restored.store,
        &mut restored.frame,
        &mut restored.frame_dirty,
    );
    restored.frame = original;
    restored.frame_dirty = original_dirty;
    restored.known = known;
    restored.known_epoch = known_epoch;
    match result {
        Ok(answer) => answer,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}
/// Prepare a worker-local store representation of the shared shape.
pub fn prepare<S>(buffers: &mut FileBuffers<S>, shape: &Shape) -> S::Prepared
where
    S: Tables,
{
    buffers.as_mut().store.prepare(shape)
}
/// Open the ordinary reusable output writer.
pub fn write<S>(buffers: &mut FileBuffers<S>, shape: &S::Prepared, room: RowCount) -> S::Writer
where
    S: Tables,
{
    buffers.as_mut().store.write(shape, room)
}
/// Open a writer for copied source columns followed by computed columns.
pub fn write_prefix<S>(
    buffers: &mut FileBuffers<S>,
    shape: &S::Prepared,
    source: &impl StoredRead,
) -> S::Writer
where
    S: Tables,
{
    buffers.as_mut().store.write_prefix(shape, source)
}
/// Open the store's raw provider fill.
pub fn write_filled<S>(buffers: &mut FileBuffers<S>, shape: &S::Prepared) -> S::Filler
where
    S: Tables,
{
    buffers.as_mut().store.write_filled(shape)
}
/// Validate fill widths and lengths before exposing its words.
///
/// # Errors
/// Returns the store error if filled columns do not agree with their prepared schema.
pub fn filled<S>(
    buffers: &mut FileBuffers<S>,
    filler: S::Filler,
) -> Result<S::Validated, TableError>
where
    S: Tables,
{
    buffers.as_mut().store.filled(filler)
}
/// Borrow untranslated sequential columns from a validated fill.
pub fn raw<'t, Store>(
    buffers: &FileBuffers<Store>,
    slot: &'t Store::Validated,
) -> impl TableColumns + Copy + 't + use<'t, Store>
where
    Store: 't,
    Store: Tables,
{
    buffers.as_ref().store.raw(slot)
}
/// Install the worker's word map only on the first whole bind.
pub fn bind_words<S>(
    buffers: &mut FileBuffers<S>,
    slot: &S::Validated,
    make: impl FnOnce() -> WordMap,
) where
    S: Tables,
{
    buffers.as_mut().store.bind_words(slot, make);
}
/// Return the translated table handle.
pub fn bound<S>(buffers: &FileBuffers<S>, slot: &S::Validated) -> S::Table
where
    S: Tables,
{
    buffers.as_ref().store.bound(slot)
}
/// Lend a full reader independently of the lifetime of the worker borrow.
pub fn read<'t, S>(buffers: &mut FileBuffers<S>, value: &'t S::Table) -> S::Reader<'t>
where
    S: 't,
    S: Tables,
{
    buffers.as_ref().store.read(value)
}
/// Open a writer for packed rule answers.
pub fn write_answers<S>(
    buffers: &mut FileBuffers<S>,
    shape: &S::Prepared,
    room: RowCount,
) -> S::AnswerWriter
where
    S: Tables,
{
    buffers.as_mut().store.write_answers(shape, room)
}
/// Compose ordered pieces of a population, preserving structural refusals.
///
/// # Errors
/// Returns the store error if a packed column cannot populate the requested shape.
pub fn population<S>(
    buffers: &mut FileBuffers<S>,
    shape: &S::Prepared,
    packed: &[&S::Packed],
) -> Result<S::Table, TableError>
where
    S: Tables,
{
    buffers.as_mut().store.population(shape, packed)
}
/// Compare actual rows through the store's equality contract.
pub fn same_rows<S>(
    buffers: &FileBuffers<S>,
    left: &S::Table,
    right: &S::Table,
) -> PopulationEquality
where
    S: Tables,
{
    buffers.as_ref().store.same_rows(left, right)
}
/// Release a table to the worker.
pub fn release<S>(buffers: &mut FileBuffers<S>, value: S::Table)
where
    S: Tables,
{
    buffers.as_mut().store.release(value);
}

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
impl<K: KernelPrepare, T: Send + Sync, I: Instruments> RunService<K, T, I> {
    /// Install the same kernels, early checks and observer for all nested producer calls.
    pub fn new(kernels: K, stops: T, instruments: I) -> Self {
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

    /// Borrow the installed observer.
    fn instruments(&self) -> &I {
        &self.instruments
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
    service.instruments()
}

/// Install the worker-local table store and empty memo slots.
pub(crate) fn worker<S>(store: S) -> FileBuffers<S>
where
    S: Tables,
{
    FileBuffers::from(super::types::WorkerStorage {
        store,
        frame: Vec::new(),
        frame_dirty: Vec::new(),
        fills: rustc_hash::FxHashSet::default(),
        known: Vec::new(),
        known_epoch: super::types::StopEpoch(1),
        constants: Vec::new(),
        protected: Vec::new(),
        made: Vec::new(),
        prepared_shapes: Vec::new(),
        shape_index: rustc_hash::FxHashMap::default(),
        prepared: rustc_hash::FxHashMap::default(),
        temporaries: Vec::new(),
        worklist:
            crate::operator_catalog::collections::operators::worklist::item::WorkQueue::default(),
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
    })
}

/// Advance the `known` epoch in O(1), zeroing stored epochs only on 32-bit wraparound.
/// Sparsely release only the file-local frame slots written during the current file,
/// keeping the `frame` buffer intact to avoid per-file full-length clears and resizes.
fn clear_dirty<S>(
    store: &mut S,
    frame: &mut [NodeTable<TableHandle<S::Table>>],
    dirty: &mut Vec<PlanNodeId>,
) where
    S: Tables,
{
    for node in dirty.drain(..) {
        let ordinal = crate::prepare::concepts::demands::service::plan_index(node).0;
        if let Some(slot) = frame.get_mut(ordinal)
            && let NodeTable::Materialized(TableHandle::Owned(value)) =
                std::mem::replace(slot, NodeTable::Absent)
        {
            store.release(value);
        }
    }
}

/// Return uniquely owned result storage to this worker.
pub(super) fn clear<S>(store: &mut S, frame: &mut Vec<NodeTable<TableHandle<S::Table>>>)
where
    S: Tables,
{
    for node in frame.drain(..) {
        if let NodeTable::Materialized(TableHandle::Owned(value)) = node {
            store.release(value);
        }
    }
}

/// Keep the node result in its declared scope.
/// Overwriting an already-populated slot (e.g. a worklist re-seed) advances `known_epoch` in O(1).
pub(crate) fn install<S>(
    buffers: &mut FileBuffers<S>,
    node: PlanNodeId,
    value: NodeTable<TableHandle<S::Table>>,
    scope: StepScope,
) where
    S: Tables,
{
    let state = buffers.as_mut();
    let overwritten = match scope {
        StepScope::CrossFile => replace(&mut state.store, &mut state.constants, node, value),
        StepScope::PerFile => replace_frame(
            &mut state.store,
            &mut state.frame,
            &mut state.frame_dirty,
            node,
            value,
        ),
    };
    if overwritten == SlotReplacement::Overwritten {
        crate::run::concepts::inputs::service::clear_known(
            &mut state.known,
            &mut state.known_epoch,
        );
    }
}

/// Whether replacing a memo slot overwrote an existing populated entry.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotReplacement {
    /// Slot was previously `Absent` (first population in this file/request).
    FirstWrite,
    /// Slot already held a `Materialized` or `Empty` value (e.g. worklist re-seed).
    Overwritten,
}

/// Replace one file-local frame entry and record its node in `dirty` when first populated.
fn replace_frame<S>(
    store: &mut S,
    frame: &mut Vec<NodeTable<TableHandle<S::Table>>>,
    dirty: &mut Vec<PlanNodeId>,
    node: PlanNodeId,
    value: NodeTable<TableHandle<S::Table>>,
) -> SlotReplacement
where
    S: Tables,
{
    let ordinal = crate::prepare::concepts::demands::service::plan_index(node).0;
    let is_present = !matches!(value, NodeTable::Absent);
    if let Some(slot) = frame.get_mut(ordinal) {
        let was_absent = matches!(slot, NodeTable::Absent);
        if let NodeTable::Materialized(TableHandle::Owned(old)) = std::mem::replace(slot, value) {
            store.release(old);
        }
        if was_absent && is_present {
            dirty.push(node);
        }
        if was_absent {
            SlotReplacement::FirstWrite
        } else {
            SlotReplacement::Overwritten
        }
    } else {
        frame.resize_with(ordinal, || NodeTable::Absent);
        frame.push(value);
        if is_present {
            dirty.push(node);
        }
        SlotReplacement::FirstWrite
    }
}

/// Replace one owned result without stranding the previous table in a transient frame.
pub(super) fn replace<S>(
    store: &mut S,
    frame: &mut Vec<NodeTable<TableHandle<S::Table>>>,
    node: PlanNodeId,
    value: NodeTable<TableHandle<S::Table>>,
) -> SlotReplacement
where
    S: Tables,
{
    let ordinal = crate::prepare::concepts::demands::service::plan_index(node).0;
    if let Some(slot) = frame.get_mut(ordinal) {
        let was_absent = matches!(slot, NodeTable::Absent);
        if let NodeTable::Materialized(TableHandle::Owned(old)) = std::mem::replace(slot, value) {
            store.release(old);
        }
        if was_absent {
            SlotReplacement::FirstWrite
        } else {
            SlotReplacement::Overwritten
        }
    } else {
        frame.resize_with(ordinal, || NodeTable::Absent);
        frame.push(value);
        SlotReplacement::FirstWrite
    }
}

/// An ordinarily evaluated kernel or a gated-empty step counts as one run; an early stop does not.
pub(crate) fn counted<S>(buffers: &mut FileBuffers<S>, node: PlanNodeId)
where
    S: Tables,
{
    use super::types::Materialization::{Counted, Unseen};
    let state = buffers.as_mut();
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
    if usize::from(run.buffers.as_ref().store.read(&value).rows()) == 0 {
        run.buffers.as_mut().store.release(value);
        run.output = NodeTable::Empty;
    } else {
        run.output = NodeTable::Materialized(TableHandle::Owned(value));
    }
}
