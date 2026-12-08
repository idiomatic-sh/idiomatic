//! Worker-owned table handles, prepared writer shapes, and node result slots.
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::concepts::steps::types::RelationInput;
use crate::prepare::types::StepScope;
use crate::prepare::types::{Demand, PreparedProgram};
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::types::{FactRows, TableHandle};
use crate::run::types::{FileBuffers, NodeRows, NodeTable, RunCounts};

impl<T> AsRef<T> for TableHandle<T> {
    fn as_ref(&self) -> &T {
        match self {
            Self::Owned(table) | Self::Lent(table) => table,
        }
    }
}

use ryo_table::{
    CellWord, PackTables, PackedColumn, StoredRead as _, TableColumns, TableError, Tables,
};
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
    let ordinal = crate::prepare::schema::plan_index(node).0;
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
    let ordinal = crate::prepare::schema::plan_index(node).0;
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
    let ordinal = crate::prepare::schema::plan_index(node).0;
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

impl<S: Tables> std::fmt::Debug for FileBuffers<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(stringify!(FileBuffers))
            .field(stringify!(counts), &self.as_ref().counts)
            .field(stringify!(file_slots), &self.as_ref().frame.len())
            .field(stringify!(request_slots), &self.as_ref().constants.len())
            .finish_non_exhaustive()
    }
}
impl<S: Tables> std::fmt::Debug for NodeRows<'_, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Absent => f.write_str(stringify!(Absent)),
            Self::Empty => f.write_str(stringify!(Empty)),
            Self::Materialized(reader) => f
                .debug_struct(stringify!(Materialized))
                .field(stringify!(rows), &reader.rows())
                .field(stringify!(width), &reader.width())
                .finish_non_exhaustive(),
        }
    }
}
/// Add the physical reader's rows to the instrumentation count for this node.
pub(crate) fn count_input(total: &mut instrumentation::CountAmount, rows: ryo_table::RowCount) {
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
    let ordinal = crate::prepare::schema::plan_index(id).0;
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

/// A provider relation and the declared shape of its lent tables.
#[derive(Clone, Copy)]
pub(crate) struct FactSource<'a> {
    /// Physical source bound to this logical input.
    pub relation: RelationInput,
    /// Required width, resolved at preparation.
    pub shape: &'a ryo_table::Shape,
}

/// Fill on first demand in this file and read the handle once per kernel input.
/// A refused fill leaves the slot open so a kernel can retry after a stop leaf.
pub(crate) fn fact<'t, S>(
    buffers: &mut FileBuffers<S>,
    inputs: &mut impl PlanInputs<S>,
    resources: &mut impl Resources,
    program: &PreparedProgram,
    source: FactSource<'_>,
    instruments: &impl instrumentation::Instruments,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
{
    let FactSource { relation, shape } = source;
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
    let start = instruments.enter(crate::run::constants::FILL);
    let result = inputs
        .fill(relation, demand, buffers, resources.symbols())
        .and_then(|()| {
            let _first_fill = buffers.as_mut().fills.insert(relation);
            read(inputs, &buffers.as_ref().store)
        });
    let rows = result
        .as_ref()
        .map_or(0, |reader| usize::from(reader.rows()));
    instruments.leave(
        start,
        &[instrumentation::MeasurementCount {
            name: crate::run::constants::ROWS_OUT,
            value: u64::try_from(rows).unwrap_or(u64::MAX).into(),
        }],
    );
    result
}
