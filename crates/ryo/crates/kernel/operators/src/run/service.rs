//! Lifetime and access of a worker's table handles.
use super::schema::{clear, stored};
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::prepare::types::PlanNodeId;
use crate::run::types::{FileBuffers, NodeRows, NodeTable, RunCounts};

use ryo_table::{
    PopulationEquality, RowCount, Shape, StoreFactory, StoredRead, TableColumns, TableError,
    Tables, WordMap, WorkerShare,
};
/// Create the store on its owner's thread with empty frame and request memo.
pub fn open<S>(factory: &impl StoreFactory<Store = S>, share: WorkerShare) -> FileBuffers<S>
where
    S: Tables,
{
    super::schema::worker(factory.worker(share))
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
    super::schema::replace(
        &mut state.store,
        &mut state.constants,
        node,
        NodeTable::Materialized(super::types::TableHandle::Owned(value)),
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
        let ordinal = crate::prepare::schema::plan_index(*node).0;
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
