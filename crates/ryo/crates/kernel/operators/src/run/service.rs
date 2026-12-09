//! Lifetime and access of a worker's table handles.
use super::schema::FactSource;
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{Demand, PlanNodeId, StepScope};
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::{
    FactRows, FileBuffers, NodeRows, NodeTable, OperatorsPoint, RunCounts, TableHandle,
};

use ryo_table::{
    PopulationEquality, RowCount, Shape, StoreFactory, StoredRead, TableColumns, TableError,
    Tables, WordMap, WorkerShare,
};
/// Create the store on its owner's thread with empty frame and request memo.
pub fn open<S>(factory: &impl StoreFactory<Store = S>, share: WorkerShare) -> FileBuffers<S>
where
    S: Tables,
{
    worker(factory.worker(share))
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
    state.known.clear();
    replace(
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
    clear(&mut state.store, &mut state.frame);
    state.fills.clear();
    state.lines.clear();
    state.known.clear();
    state.counts = RunCounts {
        nodes_made: 0.into(),
        step_runs: 0.into(),
    };
}
/// Release request-wide seeded and constant results.
pub fn request_ended<S>(buffers: &mut FileBuffers<S>)
where
    S: Tables,
{
    let state = buffers.as_mut();
    clear(&mut state.store, &mut state.constants);
    state.protected.clear();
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
/// Temporarily isolate restricted results; release temporary tables before restoring the normal frame.
pub fn with_restricted_frame<S, R>(
    buffers: &mut FileBuffers<S>,
    visit: impl FnOnce(&mut FileBuffers<S>) -> R,
) -> R
where
    S: Tables,
{
    let original = std::mem::take(&mut buffers.as_mut().frame);
    let known = std::mem::take(&mut buffers.as_mut().known);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| visit(buffers)));
    let state = buffers.as_mut();
    clear(&mut state.store, &mut state.frame);
    state.frame = original;
    state.known = known;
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
pub fn raw<'t, S>(
    buffers: &FileBuffers<S>,
    slot: &'t S::Validated,
) -> impl TableColumns + Copy + 't + use<'t, S>
where
    S: 't,
    S: Tables,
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

pub use crate::run::concepts::resources::service::{bytes, capture_path};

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
    /// Borrow the injected kernel driver.
    fn kernels(&self) -> &K {
        &self.kernels
    }
    /// Borrow the injected early-stop collaborator.
    fn stops(&self) -> &T {
        &self.stops
    }
    /// Borrow the injected observer.
    fn instruments(&self) -> &I {
        &self.instruments
    }
}

/// Borrow the injected kernel driver for internal run helpers.
pub(crate) fn kernels_of<K, T, I>(service: &RunService<K, T, I>) -> &K {
    service.kernels()
}
/// Borrow the injected early-stop collaborator for internal run helpers.
pub(crate) fn stops_of<K, T, I>(service: &RunService<K, T, I>) -> &T {
    service.stops()
}
/// Borrow the injected instruments for internal run helpers.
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
        fills: rustc_hash::FxHashSet::default(),
        known: Vec::new(),
        constants: Vec::new(),
        protected: Vec::new(),
        made: Vec::new(),
        prepared: Vec::new(),
        sources: rustc_hash::FxHashMap::default(),
        temporaries: Vec::new(),
        worklist:
            crate::operator_catalog::collections::operators::worklist::item::WorkQueue::default(),
        ordered_walk:
            crate::operator_catalog::collections::operators::ordered_dfs::item::Walk::default(),
        graph: crate::kernels::schema::GraphScratch::default(),
        steps: Vec::new(),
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

/// Read the active frame first, then the constant memo.
pub(crate) fn stored<S>(
    buffers: &FileBuffers<S>,
    node: PlanNodeId,
) -> &NodeTable<TableHandle<S::Table>>
where
    S: Tables,
{
    let ordinal = crate::prepare::concepts::demands::service::plan_index(node).0;
    match buffers.as_ref().frame.get(ordinal) {
        None | Some(NodeTable::Absent) => buffers
            .as_ref()
            .constants
            .get(ordinal)
            .unwrap_or(&NodeTable::Absent),
        Some(value) => value,
    }
}

/// An actual empty population and a known-empty evaluation both stop downstream work.
pub(crate) fn stored_stop<S>(
    buffers: &FileBuffers<S>,
    node: PlanNodeId,
) -> crate::stops::types::StopAnswer
where
    S: Tables,
{
    match stored(buffers, node) {
        NodeTable::Empty => crate::stops::types::StopAnswer::Empty,
        NodeTable::Materialized(table)
            if usize::from(buffers.as_ref().store.read(table.as_ref()).rows()) == 0 =>
        {
            crate::stops::types::StopAnswer::Empty
        }
        NodeTable::Absent | NodeTable::Materialized(_) => crate::stops::types::StopAnswer::Proceed,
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
pub(crate) fn install<S>(
    buffers: &mut FileBuffers<S>,
    node: PlanNodeId,
    value: NodeTable<TableHandle<S::Table>>,
    scope: StepScope,
) where
    S: Tables,
{
    let state = buffers.as_mut();
    let frame = match scope {
        StepScope::CrossFile => &mut state.constants,
        StepScope::PerFile => &mut state.frame,
    };
    replace(&mut state.store, frame, node, value);
}

/// Replace one owned result without stranding the previous table in a transient frame.
pub(super) fn replace<S>(
    store: &mut S,
    frame: &mut Vec<NodeTable<TableHandle<S::Table>>>,
    node: PlanNodeId,
    value: NodeTable<TableHandle<S::Table>>,
) where
    S: Tables,
{
    let ordinal = crate::prepare::concepts::demands::service::plan_index(node).0;
    if let Some(slot) = frame.get_mut(ordinal) {
        if let NodeTable::Materialized(TableHandle::Owned(old)) = std::mem::replace(slot, value) {
            store.release(old);
        }
    } else {
        frame.resize_with(ordinal, || NodeTable::Absent);
        frame.push(value);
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

/// Add the physical reader's rows to the instrumentation count for this node.
pub(crate) fn count_input(total: &mut instrumentation::CountAmount, rows: RowCount) {
    let rows = u64::try_from(usize::from(rows)).unwrap_or(u64::MAX);
    *total = u64::from(*total).saturating_add(rows).into();
}

/// Reuse a shared recipe or bind a worker-local one on first use. Only the store
/// that owns the frame can resolve the output writer's representation.
pub(crate) fn recipe<S>(
    buffers: &mut FileBuffers<S>,
    id: PlanNodeId,
    node: &crate::prepare::types::BoundNode,
    bind: impl FnOnce() -> Result<PreparedStep, OperatorFault>,
) -> Result<std::sync::Arc<PreparedStep>, OperatorFault>
where
    S: Tables,
{
    use std::sync::Arc;
    let state = buffers.as_mut();
    let ordinal = crate::prepare::concepts::demands::service::plan_index(id).0;
    let recipe = if let Some(shared) = &node.binding
        && shared.as_ref().as_ref().scope
            == crate::kernels::concepts::recipe::types::RecipeScope::Graph
    {
        Arc::clone(shared)
    } else {
        if state.steps.len() <= ordinal {
            state.steps.resize_with(ordinal + 1, || None);
        }
        let slot = state.steps.get_mut(ordinal).ok_or(OperatorFault::NotRun)?;
        if let Some(step) = slot {
            Arc::clone(step)
        } else {
            let mut step = bind()?;
            if let crate::kernels::concepts::recipe::types::BoundOperation::Select(selection) =
                &mut step.as_mut().data
            {
                crate::operator_catalog::collections::operators::select::item::retain_answers(
                    selection,
                );
            }
            let bound = Arc::new(step);
            *slot = Some(Arc::clone(&bound));
            bound
        }
    };
    let _prepared = crate::run::concepts::writers::service::output_shape(
        &mut state.store,
        &mut state.prepared,
        id,
        &node.shape,
    )?;
    Ok(recipe)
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

/// Store an acquired table in the caller's frame and open its single immutable reader.
pub(crate) fn read_held<'t, S>(
    store: &S,
    slot: &'t std::cell::OnceCell<S::Table>,
    table: S::Table,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
{
    slot.set(table)
        .map_err(|_in_use| OperatorFault::WrongBinding)?;
    slot.get()
        .map(|stored| store.read(stored))
        .ok_or(OperatorFault::NotRun)
}

/// Fill on first demand in this file and read the handle once per kernel input.
/// A refused fill leaves the slot open so a kernel can retry after a stop leaf.
pub(crate) fn fact<'t, S, M>(
    buffers: &mut FileBuffers<S>,
    inputs: &mut impl PlanInputs<S>,
    resources: &mut impl Resources,
    source: FactSource<'_>,
    enter: impl FnOnce(OperatorsPoint) -> M,
    leave: impl FnOnce(M, &[instrumentation::MeasurementCount]),
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
{
    let FactSource {
        program,
        relation,
        shape,
    } = source;
    let read = |provider: &_, store: &S| match PlanInputs::<S>::facts(provider, relation) {
        FactRows::Lent(table) => {
            let reader = read_held(store, slot, table)?;
            if usize::from(reader.width()) == ryo_table::table::service::columns(shape).len() {
                Ok(reader)
            } else {
                Err(OperatorFault::ShapeMismatch)
            }
        }
        FactRows::Refused(reason) => Err(reason),
    };
    if buffers.as_ref().fills.contains(&relation) {
        return read(inputs, &buffers.as_ref().store);
    }
    let demand = crate::prepare::service::demands(program)
        .iter()
        .find(|entry| entry.input == relation)
        .map_or(&Demand::Exists, |entry| &entry.demand);
    let start = enter(crate::run::constants::FILL);
    let result = inputs
        .fill(relation, demand, buffers, resources.symbols())
        .and_then(|()| {
            let _first_fill = buffers.as_mut().fills.insert(relation);
            read(inputs, &buffers.as_ref().store)
        });
    let rows = result
        .as_ref()
        .map_or(0, |reader| usize::from(reader.rows()));
    leave(
        start,
        &[instrumentation::MeasurementCount {
            name: crate::run::constants::ROWS_OUT,
            value: u64::try_from(rows).unwrap_or(u64::MAX).into(),
        }],
    );
    result
}
