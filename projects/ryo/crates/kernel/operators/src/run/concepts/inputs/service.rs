//! Resolve non-node physical inputs, read stored tables, and fill provider relations without invoking collaborators.
use super::interface::InputsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::PreparedOverview;
use crate::prepare::types::{BoundSource, Demand, PreparedProgram, Producer, TreeForm};
use crate::relation_fill::interface::RelationFillServicePort as _;
use crate::run::concepts::inputs::types::{FactSource, ResolvedInput};
use crate::run::concepts::native_tables::interface::NativeTablesServicePort;
use crate::run::concepts::native_tables::schema::Projection;
use crate::run::concepts::writers::interface::WriterStoreServicePort as _;
use crate::run::types::FrameSlotEntry;
use crate::run::types::WorkerStorage;
use crate::run::types::{
    FactRows, FileBuffers, FrameColoring, FrameSlot, HeldRows, KnownStop, NativeExtent, NodeTable,
    OverflowEpoch, RunPhase, SlotDirty, StopEpoch, TableHandle, WriterSlot,
};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use crate::stops::types::StopAnswer;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::{CountAmount, Instruments};
use rustc_hash::FxHashSet;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Construct an empty [`FrameSlotEntry`] with sentinel owner.
pub(crate) fn absent_slot_entry<T>() -> FrameSlotEntry<T> {
    FrameSlotEntry {
        owner: PlanNodeId::from(u32::MAX),
        value: NodeTable::Absent,
        dirty: SlotDirty::Clean,
    }
}

/// Resolve the physical [`FrameSlot`] for `node` under `coloring`, routing protected nodes into
/// dedicated non-aliased slots so later slot-mates can never evict a protected table.
#[inline]
pub(crate) fn frame_slot_of(
    coloring: &FrameColoring,
    protected: &FxHashSet<PlanNodeId>,
    node: PlanNodeId,
) -> FrameSlot {
    let ordinal = crate::prepare::concepts::demands::service::plan_index(node).0;
    let slot_usize = match coloring {
        FrameColoring::Identity => ordinal,
        FrameColoring::Colored(table) => {
            if !protected.is_empty() && protected.contains(&node) {
                usize::from(table.slot_count).saturating_add(ordinal)
            } else {
                match table.node_to_slot.get(ordinal).copied() {
                    Some(FrameSlot(slot)) if slot != u32::MAX => {
                        usize::try_from(slot).unwrap_or(ordinal)
                    }
                    _ => usize::from(table.slot_count).saturating_add(ordinal),
                }
            }
        }
    };
    FrameSlot(u32::try_from(slot_usize).unwrap_or(u32::MAX))
}

/// Read the active frame first, then the constant memo.
#[inline]
pub(crate) fn stored<T, P>(
    state: &WorkerStorage<T, P>,
    node: PlanNodeId,
) -> &NodeTable<TableHandle<T>> {
    let slot_idx = usize::try_from(frame_slot_of(&state.coloring, &state.protected, node).0)
        .unwrap_or(usize::MAX);
    if let Some(entry) = state.frame.get(slot_idx)
        && entry.owner == node
        && !matches!(entry.value, NodeTable::Absent)
    {
        return &entry.value;
    }
    if state.constants.is_empty() {
        return &NodeTable::Absent;
    }
    state.constants.get(&node).unwrap_or(&NodeTable::Absent)
}

/// An actual empty population and a known-empty evaluation both stop downstream work.
#[inline]
pub(crate) fn stored_stop<S>(buffers: &FileBuffers<S>, node: PlanNodeId) -> StopAnswer
where
    S: Tables,
{
    match stored(&buffers.scratch, node) {
        NodeTable::Empty => StopAnswer::Empty,
        NodeTable::Materialized(table)
            if usize::from(buffers.store.read(table.as_ref()).rows()) == 0 =>
        {
            StopAnswer::Empty
        }
        NodeTable::Absent | NodeTable::Materialized(_) => StopAnswer::Proceed,
    }
}

/// Add the physical reader's rows to the instrumentation count for this node.
pub(crate) fn count_input(total: &mut CountAmount, rows: RowCount) {
    let rows = u64::try_from(usize::from(rows)).unwrap_or(u64::MAX);
    *total = u64::from(*total).saturating_add(rows).into();
}

/// Store an acquired table in the caller's frame and open its single immutable reader.
pub(crate) fn read_held<'t, S>(
    store: &S,
    slot: &'t OnceCell<S::Table>,
    table: S::Table,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
{
    if slot.set(table).is_err() {
        return Err(OperatorFault::WrongBinding);
    }
    let Some(stored) = slot.get() else {
        return Err(OperatorFault::NotRun);
    };
    Ok(store.read(stored))
}

/// Read an already-filled relation from `inputs` and validate its physical width.
pub(crate) fn read_filled_fact<'t, S>(
    buffers: &FileBuffers<S>,
    inputs: &impl PlanInputsServicePort<S>,
    source: FactSource<'_>,
    slot: &'t OnceCell<S::Table>,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
{
    match PlanInputsServicePort::<S>::facts(inputs, source.relation) {
        FactRows::Lent(table) => {
            let reader = read_held(&buffers.store, slot, table)?;
            if usize::from(reader.width()) == source.shape.as_ref().len() {
                Ok(reader)
            } else {
                Err(OperatorFault::ShapeMismatch)
            }
        }
        FactRows::Refused(reason) => Err(reason),
    }
}

/// Bump the per-file stop-memo epoch, resetting stored epochs on wraparound.
pub(crate) fn clear_known(known: &mut [KnownStop], epoch: &mut StopEpoch) {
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

/// Fill a relation on first demand in this file and validate its physical width.
/// A refused fill leaves the slot open so a kernel can retry after a stop leaf.
pub(crate) fn fill_and_read_fact<'t, S, P>(
    buffers: &mut FileBuffers<S>,
    inputs: &mut P,
    resources: &mut impl FileResourcesServicePort,
    source: FactSource<'_>,
    slot: &'t OnceCell<S::Table>,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
    P: PlanInputsServicePort<S>,
{
    let demand = PreparedOverview::from(source.program)
        .demands
        .iter()
        .find(|entry| entry.input == source.relation)
        .map_or(&Demand::Exists, |entry| &entry.demand);
    crate::relation_fill::factory::new(inputs, buffers.writes(), resources.symbols())
        .fill(source.relation, demand)?;
    let newly_filled = buffers.scratch.fills.insert(source.relation);
    let reader = read_filled_fact(buffers, inputs, source, slot)?;
    if newly_filled && usize::from(reader.rows()) == 0 {
        let state = &mut buffers.scratch;
        let rel_ord = u32::from(source.relation);
        if rel_ord < u64::BITS {
            state.empty_fills_mask.0 |= 1_u64 << rel_ord;
        } else if let Some(next) = state.empty_fills_overflow.0.checked_add(1) {
            state.empty_fills_overflow = OverflowEpoch(next);
        } else {
            state.empty_fills_overflow = OverflowEpoch(0);
            clear_known(&mut state.known, &mut state.known_epoch);
        }
    }
    Ok(reader)
}

/// Borrow a populated relation or propagate its provider refusal.
pub(crate) fn lent_relation<'p, T, P>(
    program: &'p PreparedProgram,
    id: PlanNodeId,
    buffers: &WorkerStorage<T, P>,
    phase: &RunPhase<'_>,
) -> Option<FactSource<'p>> {
    let node = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(id).0)?;
    if matches!(phase, RunPhase::File(_))
        && matches!(stored(buffers, id), NodeTable::Absent)
        && node.fault.is_none()
        && matches!(node.call, OperatorCall::Base(_))
        && !matches!(node.sources.as_slice(), [BoundSource::Tree { .. }])
        && let [Producer::Relation(relation)] = node.producers.as_slice()
    {
        return Some(FactSource {
            program,
            relation: *relation,
            shape: node.source_shapes.first()?,
        });
    }
    None
}

/// Resolve physical inputs with the selected native reader.
#[derive(Clone)]
pub(super) struct InputsService<I, T> {
    /// Observer shared with the execution that opened this service.
    instruments: I,
    /// Native reader for projected tree inputs.
    tables: T,
}
impl<I: Instruments, T: NativeTablesServicePort> InputsService<I, T> {
    /// Bind the native projection reader before resolving any input.
    pub(super) fn new(instruments: I, tables: T) -> Self {
        Self {
            instruments,
            tables,
        }
    }
}
impl<I: Instruments, T: NativeTablesServicePort> InputsServicePort for InputsService<I, T> {
    fn resolve_input<'p, 't, D, S, P, R>(
        &self,
        run: &mut Evaluation<'p, D, S, P, R>,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<ResolvedInput<'p, S::Reader<'t>>, OperatorFault>
    where
        S: Tables + 't,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::resolve_input)).into(),
            || {
                let Some(bound) = run
                    .program
                    .as_ref()
                    .nodes
                    .get(crate::prepare::concepts::demands::service::plan_index(owner).0)
                else {
                    return Err(OperatorFault::NotRun);
                };
                let Some(&source) = bound.producers.get(usize::from(ordinal)) else {
                    return Err(OperatorFault::MissingInput);
                };
                let held = |rows: HeldRows<S::Table>| match rows {
                    HeldRows::Held(table) => Ok(table),
                    HeldRows::Withheld(input) => Err(OperatorFault::Withheld(input)),
                };
                let result = match source {
                    Producer::Node(id) => {
                        if let Some(fact) = lent_relation(
                            run.program,
                            id,
                            &run.buffers.scratch,
                            &run.inputs.phase(),
                        ) {
                            return Ok(ResolvedInput::Fact(fact));
                        }
                        return Ok(ResolvedInput::Node(id));
                    }
                    Producer::Frontier(place) => held(run.inputs.frontier(place))?,
                    Producer::Hosted(number) => held(run.inputs.hosted(number))?,
                    Producer::Supplied(number) => held(run.inputs.supplied(number))?,
                    Producer::Observation(place) => held(run.inputs.observation(place))?,
                    Producer::Relation(id) => match (
                        bound.sources.get(usize::from(ordinal)),
                        run.inputs.phase(),
                        run.inputs.native_extent(id),
                    ) {
                        (
                            Some(BoundSource::Tree { form, columns, .. }),
                            RunPhase::File(file),
                            extent @ (NativeExtent::Own | NativeExtent::Whole),
                        ) if *form != TreeForm::TokenLinks => {
                            let Some(shape) = bound.source_shapes.get(usize::from(ordinal)) else {
                                return Err(OperatorFault::MissingInput);
                            };
                            self.tables.materialize(
                                run.buffers,
                                run.inputs,
                                run.resources,
                                Projection {
                                    writer: if matches!(bound.call, OperatorCall::Base(_)) {
                                        WriterSlot::Output(owner)
                                    } else {
                                        WriterSlot::Source
                                    },
                                    shape,
                                    form: *form,
                                    columns,
                                },
                                extent,
                                file,
                            )?
                        }
                        _ => {
                            let Some(shape) = bound.source_shapes.get(usize::from(ordinal)) else {
                                return Err(OperatorFault::MissingInput);
                            };
                            return Ok(ResolvedInput::Fact(FactSource {
                                program: run.program,
                                relation: id,
                                shape,
                            }));
                        }
                    },
                };
                let reader = read_held(&run.buffers.store, slot, result)?;
                count_input(&mut run.rows_in, reader.rows());
                Ok(ResolvedInput::Ready(reader))
            },
        )
    }
}

/// Open an already-evaluated upstream node table into `slot` and record its row count.
pub(crate) fn open_node_input<'t, D, S, P, R>(
    run: &mut Evaluation<'_, D, S, P, R>,
    owner: PlanNodeId,
    ordinal: SourceOrdinal,
    producer: PlanNodeId,
    slot: &'t OnceCell<S::Table>,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
{
    let Some(bound) = run
        .program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(owner).0)
    else {
        return Err(OperatorFault::NotRun);
    };
    #[cfg(debug_assertions)]
    if matches!(run.buffers.scratch.coloring, FrameColoring::Colored(_)) {
        debug_assert!(
            !run.buffers.scratch.released_nodes.contains(&producer),
            "reading PlanNodeId({producer:?}) after static release in same file"
        );
    }
    let result = match stored(&run.buffers.scratch, producer) {
        NodeTable::Materialized(value) => value.as_ref().clone(),
        NodeTable::Absent => return Err(OperatorFault::NotRun),
        NodeTable::Empty => {
            let Some(shape) = bound.source_shapes.get(usize::from(ordinal)) else {
                return Err(OperatorFault::MissingInput);
            };
            run.buffers
                .store
                .empty_source(&mut run.buffers.scratch, producer, shape)?
        }
    };
    let reader = read_held(&run.buffers.store, slot, result)?;
    count_input(&mut run.rows_in, reader.rows());
    Ok(reader)
}
