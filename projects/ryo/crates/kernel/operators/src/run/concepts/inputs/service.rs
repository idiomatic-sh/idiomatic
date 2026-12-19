//! The `inputs` service.

use super::interface::InputsServicePort;
use super::schema::{InputCount, ProducerLoan};
use super::types::ResolvedInput;
use crate::fact_reader::types::FactSource;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundSource, Producer, TreeForm};
use crate::run::concepts::input_reader::interface::InputReaderServicePort;
use crate::run::concepts::input_store::interface::InputStoreServicePort;
use crate::run::concepts::inputs::schema::StorageTable;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort as _;
use crate::run::concepts::native_tables::interface::{NativeReadPolicy, NativeTablesServicePort};
use crate::run::concepts::native_tables::schema::NativeProjection;
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
#[cfg(debug_assertions)]
use crate::run::types::FrameColoring;
use crate::run::types::{
    ColumnMask, FactRows, HeldRows, NativeExtent, NodeTable, RunPhase, WriterSlot,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::borrow::Borrow;
use std::cell::OnceCell;

/// Select the native table reader once for all inputs of this worker.
#[derive(Clone)]
pub(super) struct InputsService<Policy, Y, Run = ()> {
    /// Borrow the observer and materializer as one configured unit.
    policy: Policy,
    /// Output allocation for inputs with a known shape but no rows.
    writers: Y,
    /// Exclusive evaluation loan, present only during a read.
    run: Run,
}

impl<I: Instruments, T: NativeTablesServicePort, Y: WritersServicePort>
    InputsService<NativeReadPolicy<I, T>, Y>
{
    /// Retain each independently selected collaborator.
    pub(super) fn new(instruments: I, tables: T, writers: Y) -> Self {
        Self {
            policy: NativeReadPolicy {
                instruments,
                tables,
            },
            writers,
            run: (),
        }
    }
}

impl<I, T, Y> AsRef<T> for InputsService<NativeReadPolicy<I, T>, Y> {
    fn as_ref(&self) -> &T {
        &self.policy.tables
    }
}
impl<I, T, Y> Borrow<Y> for InputsService<NativeReadPolicy<I, T>, Y> {
    fn borrow(&self) -> &Y {
        &self.writers
    }
}
impl<I: Instruments, T: NativeTablesServicePort, Y: WritersServicePort> InputsServicePort
    for InputsService<NativeReadPolicy<I, T>, Y>
{
    type Kit = I;
    fn observer(&self) -> &I {
        &self.policy.instruments
    }
    type Reader<'a, 'p, D, S, P, R>
        = InputsService<NativeReadPolicy<&'a I, &'a T>, &'a Y, &'a mut Evaluation<'p, D, S, P, R>>
    where
        Self: 'a,
        'p: 'a,
        D: 'p,
        S: Tables + 'p,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}

impl<
    'a,
    'p,
    I: Instruments,
    T: NativeTablesServicePort,
    Y: WritersServicePort,
    W: InputsServicePort<Kit = I> + AsRef<T> + Borrow<Y>,
    D,
    S: Tables,
    P,
    R,
> From<(&'a W, &'a mut Evaluation<'p, D, S, P, R>)>
    for InputsService<NativeReadPolicy<&'a I, &'a T>, &'a Y, &'a mut Evaluation<'p, D, S, P, R>>
{
    fn from((worker, run): (&'a W, &'a mut Evaluation<'p, D, S, P, R>)) -> Self {
        Self {
            policy: NativeReadPolicy {
                instruments: worker.observer(),
                tables: worker.as_ref(),
            },
            writers: <W as Borrow<Y>>::borrow(worker),
            run,
        }
    }
}
impl<
    'p,
    I: Instruments,
    T: NativeTablesServicePort,
    Y: WritersServicePort,
    D,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
> InputReaderServicePort<'p, S>
    for InputsService<NativeReadPolicy<&I, &T>, &Y, &mut Evaluation<'p, D, S, P, R>>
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
        self.policy.instruments.measure_result(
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
                        if let ProducerLoan::Lent(fact) = ProducerLoan::from((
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
                                self.policy.tables,
                                FrameLoan(&mut *run.buffers),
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
                                    used_columns: ColumnMask::ALL,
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
        let result = match StorageTable::from((&run.buffers.scratch, producer)).0 {
            NodeTable::Materialized(value) => value.as_ref().clone(),
            NodeTable::Absent => return Err(OperatorFault::NotRun),
            NodeTable::Empty => {
                let Some(shape) = bound.source_shapes.get(usize::from(ordinal)) else {
                    return Err(OperatorFault::MissingInput);
                };
                Y::Session::from((self.writers, FrameLoan(&mut *run.buffers)))
                    .empty_source(producer, shape)?
            }
        };
        let reader = run.buffers.store.read_held(slot, result)?;
        run.rows_in = InputCount::from((run.rows_in, reader.rows())).0;
        Ok(reader)
    }
}

impl<S: Tables> InputStoreServicePort for S {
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
}
