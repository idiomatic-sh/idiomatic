//! The `inputs` service.

use super::interface::InputsServicePort;
use super::schema::{InputCount, RelationSource};
use super::types::{FactSource, ResolvedInput};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundSource, Producer, TreeForm};
use crate::relation_fill::interface::RelationFillServicePort as _;
use crate::run::concepts::fact_reader::interface::FactReaderServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort as _;
use crate::run::concepts::input_reader::interface::InputReaderServicePort;
use crate::run::concepts::input_store::interface::InputStoreServicePort;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort as _;
use crate::run::concepts::native_tables::interface::NativeTablesServicePort;
use crate::run::concepts::native_tables::schema::NativeProjection;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::FileBuffers;
use crate::run::types::{
    FactRows, FrameColoring, HeldRows, NativeExtent, NodeTable, OverflowEpoch, RunPhase,
    WorkerStorage, WriterSlot,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Select the native table reader once for all inputs of this worker.
#[derive(Clone)]
pub(super) struct InputsService<I, T> {
    /// Worker observer.
    instruments: I,
    /// Selected native projections.
    tables: T,
}

impl<I: Instruments, T: NativeTablesServicePort> InputsService<I, T> {
    /// Retain each independently selected collaborator.
    pub(super) fn new(instruments: I, tables: T) -> Self {
        Self {
            instruments,
            tables,
        }
    }
}

impl<I, T: NativeTablesServicePort> AsRef<T> for InputsService<I, T> {
    fn as_ref(&self) -> &T {
        &self.tables
    }
}
impl<I: Instruments, T: NativeTablesServicePort> InputsServicePort for InputsService<I, T> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type Reader<'a, 'p, D, S, P, R>
        = InputReaderService<'a, 'p, Self, T, D, S, P, R>
    where
        Self: 'a,
        'p: 'a,
        D: 'p,
        S: Tables + 'p,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}

/// Borrow the installed reader and one evaluation while acquiring a physical input.
pub(super) struct InputReaderService<'a, 'p, W: InputsServicePort, T, D, S: Tables, P, R> {
    /// Instrumentation selected by the worker.
    instruments: &'a W::Kit,
    /// Native projections for this input.
    tables: &'a T,
    /// Provider, store and resources of the active invocation.
    run: &'a mut Evaluation<'p, D, S, P, R>,
}
impl<'a, 'p, I: Instruments, W: InputsServicePort<Kit = I>, T, D, S: Tables, P, R>
    InputReaderService<'a, 'p, W, T, D, S, P, R>
{
    /// Bind the execution once, before reading producer ordinals.
    pub(super) fn new(
        instruments: &'a I,
        tables: &'a T,
        run: &'a mut Evaluation<'p, D, S, P, R>,
    ) -> Self {
        Self {
            instruments,
            tables,
            run,
        }
    }
}
impl<'a, 'p, W: InputsServicePort + AsRef<T>, T: NativeTablesServicePort, D, S: Tables, P, R>
    From<(&'a W, &'a mut Evaluation<'p, D, S, P, R>)>
    for InputReaderService<'a, 'p, W, T, D, S, P, R>
{
    fn from((worker, run): (&'a W, &'a mut Evaluation<'p, D, S, P, R>)) -> Self {
        Self::new(worker.observer(), worker.as_ref(), run)
    }
}
impl<
    'p,
    W: InputsServicePort,
    T: NativeTablesServicePort,
    D,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
> InputReaderServicePort<'p, S> for InputReaderService<'_, 'p, W, T, D, S, P, R>
{
    fn resolve_input<'t>(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<ResolvedInput<'p, S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        let run = &mut *self.run;
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::resolve_input)).into(),
            || {
                let Some(bound) = run.program.as_ref().nodes.get(NodeAddress::from(owner).0) else {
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
                        if let RelationSource::Lent(fact) = RelationSource::from((
                            run.program,
                            id,
                            &run.buffers.scratch,
                            &run.inputs.phase(),
                        )) {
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
                            T::Rows::from((
                                self.tables,
                                &mut *run.buffers,
                                &*run.inputs,
                                &mut *run.resources,
                            ))
                            .materialize(
                                NativeProjection {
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
                let reader = run.buffers.store.read_held(slot, result)?;
                run.rows_in = InputCount::from((run.rows_in, reader.rows())).0;
                Ok(ResolvedInput::Ready(reader))
            },
        )
    }

    fn open_node_input<'t>(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        producer: PlanNodeId,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<S::Reader<'t>, OperatorFault>
    where
        S: 't,
    {
        let run = &mut *self.run;
        let Some(bound) = run.program.as_ref().nodes.get(NodeAddress::from(owner).0) else {
            return Err(OperatorFault::NotRun);
        };
        #[cfg(debug_assertions)]
        if matches!(run.buffers.scratch.coloring, FrameColoring::Colored(_)) {
            debug_assert!(
                !run.buffers.scratch.released_nodes.contains(&producer),
                "reading PlanNodeId({producer:?}) after static release in same file"
            );
        }
        let result = match <&NodeTable<_>>::from((&run.buffers.scratch, producer)) {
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
        let reader = run.buffers.store.read_held(slot, result)?;
        run.rows_in = InputCount::from((run.rows_in, reader.rows())).0;
        Ok(reader)
    }
}

impl<S: Tables> InputStoreServicePort for S {
    type Facts<'a, I, P, R>
        = FactReaderService<'a, I, S, P, R>
    where
        Self: 'a,
        I: Instruments + 'a,
        P: PlanInputsServicePort<Self> + 'a,
        R: FileResourcesServicePort + 'a;
    fn read_held<'t>(
        &self,
        slot: &'t OnceCell<Self::Table>,
        table: Self::Table,
    ) -> Result<Self::Reader<'t>, OperatorFault>
    where
        Self: 't,
    {
        if slot.set(table).is_err() {
            return Err(OperatorFault::WrongBinding);
        }
        let Some(stored) = slot.get() else {
            return Err(OperatorFault::NotRun);
        };
        Ok(self.read(stored))
    }

    fn read_filled_fact<'t>(
        &self,
        source: FactSource<'_>,
        slot: &'t OnceCell<Self::Table>,
        facts: FactRows<Self::Table>,
    ) -> Result<Self::Reader<'t>, OperatorFault>
    where
        Self: 't,
    {
        match facts {
            FactRows::Lent(table) => {
                let reader = self.read_held(slot, table)?;
                if usize::from(reader.width()) == source.shape.as_ref().len() {
                    Ok(reader)
                } else {
                    Err(OperatorFault::ShapeMismatch)
                }
            }
            FactRows::Refused(reason) => Err(reason),
        }
    }

    fn read_new_fact<'t>(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        source: FactSource<'_>,
        slot: &'t OnceCell<Self::Table>,
        facts: FactRows<Self::Table>,
    ) -> Result<Self::Reader<'t>, OperatorFault>
    where
        Self: 't,
    {
        let newly_filled = state.fills.insert(source.relation);
        // A successful provider fill survives a refused loan. Only the first
        // validated table can establish emptiness for the stop memo.
        let reader = self
            .read_filled_fact(source, slot, facts)
            .inspect_err(|_| {
                if newly_filled {
                    state.pending_loans.push(source.relation);
                }
            })?;
        if !newly_filled {
            let Some(index) = state
                .pending_loans
                .iter()
                .position(|&relation| relation == source.relation)
            else {
                return Ok(reader);
            };
            let _resolved = state.pending_loans.swap_remove(index);
        }
        if usize::from(reader.rows()) == 0 {
            let rel_ord = u32::from(source.relation);
            if rel_ord < u64::BITS {
                state.empty_fills_mask.0 |= 1_u64 << rel_ord;
            } else if let Some(next) = state.empty_fills_overflow.0.checked_add(1) {
                state.empty_fills_overflow = OverflowEpoch(next);
            } else {
                state.empty_fills_overflow = OverflowEpoch(0);
                self.clear_known(state);
            }
        }
        Ok(reader)
    }
}

/// A single demand over the selected store and file provider.
pub(crate) struct FactReaderService<'a, I, S: Tables, P, R> {
    /// Recorder of the kernel or gate issuing this demand.
    instruments: &'a I,
    /// Retained storage for this invocation.
    buffers: &'a mut FileBuffers<S>,
    /// Provider that selects the concrete fill implementation.
    inputs: &'a mut P,
    /// Current file dictionary.
    resources: &'a mut R,
}

impl<'a, I: Instruments, S: Tables, P, R> FactReaderService<'a, I, S, P, R> {
    /// Borrow the active dependencies without opening or filling a relation.
    pub(super) fn new(
        instruments: &'a I,
        buffers: &'a mut FileBuffers<S>,
        inputs: &'a mut P,
        resources: &'a mut R,
    ) -> Self {
        Self {
            instruments,
            buffers,
            inputs,
            resources,
        }
    }
}

impl<'a, I: Instruments, S: Tables, P, R>
    From<(&'a I, &'a mut FileBuffers<S>, &'a mut P, &'a mut R)>
    for FactReaderService<'a, I, S, P, R>
{
    fn from(
        (instruments, buffers, inputs, resources): (
            &'a I,
            &'a mut FileBuffers<S>,
            &'a mut P,
            &'a mut R,
        ),
    ) -> Self {
        Self::new(instruments, buffers, inputs, resources)
    }
}

impl<I: Instruments, S: Tables, P: PlanInputsServicePort<S>, R: FileResourcesServicePort>
    FactReaderServicePort<S> for FactReaderService<'_, I, S, P, R>
{
    fn read_fact<'t>(
        self,
        source: FactSource<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<S::Reader<'t>, OperatorFault>
    where
        S: 't,
    {
        let relation = source.relation;
        if self.buffers.scratch.fills.contains(&relation) {
            let facts = self.inputs.facts(relation);
            if self.buffers.scratch.pending_loans.contains(&relation) {
                return self.buffers.store.read_new_fact(
                    &mut self.buffers.scratch,
                    source,
                    slot,
                    facts,
                );
            }
            return self.buffers.store.read_filled_fact(source, slot, facts);
        }
        let start = self.instruments.enter(crate::run::constants::FILL.into());
        let filled = P::Fill::from((
            &mut *self.inputs,
            self.buffers.writes(),
            self.resources.symbols(),
        ))
        .fill(relation, source.into())
        .and_then(|()| {
            self.buffers.store.read_new_fact(
                &mut self.buffers.scratch,
                source,
                slot,
                self.inputs.facts(relation),
            )
        });
        let rows = filled
            .as_ref()
            .map_or(0, |reader| usize::from(reader.rows()));
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: crate::run::constants::ROWS_OUT.into(),
                value: u64::try_from(rows).unwrap_or(u64::MAX).into(),
            }],
        );
        filled
    }
}
