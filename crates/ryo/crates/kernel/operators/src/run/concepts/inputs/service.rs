//! Open a physical input once and preserve a frame gate's reader for its kernel.
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::{BoundSource, PreparedProgram, Producer, TreeForm};
use crate::run::concepts::native_tables::service as native;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::{PlanInputs, RunDriver};
use crate::run::schema::FactSource;
use crate::run::service::{count_input, read_held, stored, table};
use crate::run::types::{
    FileBuffers, HeldRows, NativeExtent, NodeTable, RunPhase, SourceSlot, WriterSlot,
};
use ryo_table::{StoredRead as _, Tables};

/// A frame may decline the kernel before any of its other inputs are touched.
pub(crate) enum FrameInput<R> {
    /// No frame gate is required.
    Unopened,
    /// The first required source has no rows.
    Empty,
    /// Its opened reader will supply the kernel's first required input.
    Ready(R),
}

/// Pull the frame gate before preparing a kernel and retain its reader when it has rows.
pub(crate) fn frame_input<'t, S, D, P, R>(
    driver: &D,
    program: &PreparedProgram,
    node: PlanNodeId,
    buffers: &mut FileBuffers<S>,
    inputs: &mut P,
    resources: &mut R,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<FrameInput<S::Reader<'t>>, OperatorFault>
where
    S: Tables + 't,
    D: RunDriver<S>,
    P: PlanInputs<S>,
    R: Resources,
{
    let Some(producer) = crate::stops::service::frame_gate(program, node) else {
        return Ok(FrameInput::Unopened);
    };
    let reader = if let Some(source) = lent_relation(program, producer, buffers, &inputs.phase()) {
        driver.read_fact(buffers, inputs, resources, source, slot)?
    } else {
        driver.run(program, producer, buffers, inputs, resources)?;
        match table(buffers, producer) {
            NodeTable::Empty => return Ok(FrameInput::Empty),
            NodeTable::Absent => return Err(OperatorFault::NotRun),
            NodeTable::Materialized(table) => read_held(&buffers.as_ref().store, slot, table)?,
        }
    };
    Ok(if usize::from(reader.rows()) == 0 {
        FrameInput::Empty
    } else {
        FrameInput::Ready(reader)
    })
}

/// Use a previously opened frame gate, or pull this required input on its first read.
pub(crate) fn primary<'t, S, D, P, R>(
    run: &mut crate::kernels::types::Evaluation<'t, D, S, P, R>,
    ordinal: SourceOrdinal,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
    D: RunDriver<S>,
    P: PlanInputs<S>,
    R: Resources,
{
    if let Some(reader) = run.primary_reader {
        count_input(&mut run.rows_in, reader.rows());
        return Ok(reader);
    }
    read_input(run, ordinal, &run.frame_slots[0])
}

/// Lend a reader from the caller's slot, sharing its schema validation and row accounting.
pub(crate) fn read_input<'t, S, D, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    ordinal: SourceOrdinal,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
    D: RunDriver<S>,
    P: PlanInputs<S>,
    R: Resources,
{
    read_source(run, run.node, ordinal, slot)
}

/// Resolve a fused producer, then use its one reader for accounting and row access.
pub(crate) fn read_source<'t, S, D, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    owner: PlanNodeId,
    ordinal: SourceOrdinal,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
    D: RunDriver<S>,
    P: PlanInputs<S>,
    R: Resources,
{
    let bound = run
        .program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(owner).0)
        .ok_or(OperatorFault::NotRun)?;
    let source = *bound
        .producers
        .get(usize::from(ordinal))
        .ok_or(OperatorFault::MissingInput)?;
    let held = |rows: HeldRows<S::Table>| match rows {
        HeldRows::Held(table) => Ok(table),
        HeldRows::Withheld(input) => Err(OperatorFault::Withheld(input)),
    };
    let result = match source {
        Producer::Node(id) => {
            if lent_relation(run.program, id, run.buffers, &run.inputs.phase()).is_some() {
                return read_source(run, id, 0.into(), slot);
            }
            run.driver
                .run(run.program, id, run.buffers, run.inputs, run.resources)?;
            match table(run.buffers, id) {
                NodeTable::Materialized(table) => table,
                NodeTable::Absent => return Err(OperatorFault::NotRun),
                NodeTable::Empty => {
                    let shape = bound
                        .source_shapes
                        .get(usize::from(ordinal))
                        .ok_or(OperatorFault::MissingInput)?;
                    crate::run::concepts::writers::service::empty_source(run.buffers, id, shape)?
                }
            }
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
            ) if *form != TreeForm::TokenLinks => native::materialize(
                run.buffers,
                run.inputs,
                run.resources,
                native::Projection {
                    writer: if matches!(bound.call, OperatorCall::Base(_)) {
                        WriterSlot::Output(owner)
                    } else {
                        WriterSlot::Source(SourceSlot {
                            node: owner,
                            input: ordinal,
                        })
                    },
                    shape: bound
                        .source_shapes
                        .get(usize::from(ordinal))
                        .ok_or(OperatorFault::MissingInput)?,
                    form: *form,
                    columns,
                },
                extent,
                file,
            )?,
            _ => {
                let reader = run.driver.read_fact(
                    run.buffers,
                    run.inputs,
                    run.resources,
                    FactSource {
                        program: run.program,
                        relation: id,
                        shape: bound
                            .source_shapes
                            .get(usize::from(ordinal))
                            .ok_or(OperatorFault::MissingInput)?,
                    },
                    slot,
                )?;
                count_input(&mut run.rows_in, reader.rows());
                return Ok(reader);
            }
        },
    };
    let reader = read_held(&run.buffers.as_ref().store, slot, result)?;
    count_input(&mut run.rows_in, reader.rows());
    Ok(reader)
}

/// Borrow the prepared graph data or fork its matcher for this worker on its first read.
#[cfg(test)]
pub(crate) fn worker_step<S>(
    driver: &impl RunDriver<S>,
    program: &PreparedProgram,
    node: PlanNodeId,
    buffers: &mut FileBuffers<S>,
    inputs: &impl PlanInputs<S>,
    resources: &mut impl Resources,
) -> Result<std::sync::Arc<crate::kernels::concepts::recipe::types::PreparedStep>, OperatorFault>
where
    S: Tables,
{
    driver.worker_step(program, node, buffers, inputs, resources)
}

/// Borrow a populated relation or propagate its provider refusal.
fn lent_relation<'p, S>(
    program: &'p PreparedProgram,
    id: PlanNodeId,
    buffers: &FileBuffers<S>,
    phase: &RunPhase<'_>,
) -> Option<FactSource<'p>>
where
    S: Tables,
{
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
