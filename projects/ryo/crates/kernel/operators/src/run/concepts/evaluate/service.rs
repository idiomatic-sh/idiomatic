//! Demand-driven node evaluation and worker recipe caching.
use super::interface::EvaluateServicePort;
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::kernels::interface::Kernels;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prepare::types::{BoundNode, PreparedProgram, StepScope};
use crate::run::concepts::inputs::service::{
    fill_and_read_fact, lent_relation, read_filled_fact, read_held, stored,
};
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::{PlanInputs, Run};
use crate::run::service::{counted, instruments_of, kernels_of, rows, stops_of, table};
use crate::run::types::{FileBuffers, NodeRows, NodeTable, RunPhase, TableHandle};
use crate::steps::types::PlanNodeId;
use crate::stops::interface::Stops;
use crate::stops::types::StopAnswer;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::types::{CellWord, Count, RowCount},
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use std::sync::Arc;

/// Look up the bound node metadata for `node`.
pub(crate) fn bound_node(
    program: &PreparedProgram,
    node: PlanNodeId,
) -> Result<&BoundNode, OperatorFault> {
    let Ok(ordinal) = usize::try_from(u32::from(node)) else {
        return Err(OperatorFault::MissingInput);
    };
    let Some(bound) = program.as_ref().nodes.get(ordinal) else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(bound)
}

/// Determine the storage lifetime of a bound node in the current phase.
pub(crate) fn node_lifetime(bound: &BoundNode, phase: &RunPhase<'_>) -> StepScope {
    match phase {
        RunPhase::File(_) => bound.lifetime,
        RunPhase::AfterLastFile(_) => StepScope::CrossFile,
    }
}

/// Return a cached shared or worker-local step recipe if already prepared, ensuring the output shape exists.
pub(crate) fn cached_recipe<S>(
    buffers: &mut FileBuffers<S>,
    id: PlanNodeId,
    node: &BoundNode,
) -> Option<Arc<PreparedStep>>
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    let ordinal = crate::prepare::concepts::demands::service::plan_index(id).0;
    let found = if let Some(shared) = &node.binding
        && shared.as_ref().as_ref().scope
            == crate::kernels::concepts::recipe::types::RecipeScope::Graph
    {
        Some(Arc::clone(shared))
    } else {
        state
            .steps
            .get(ordinal)
            .and_then(Option::as_ref)
            .map(Arc::clone)
    };
    if found.is_some() {
        let _slot = crate::run::concepts::writers::service::ensure_output_slot(
            &mut buffers.store,
            state,
            crate::run::types::WriterSlot::Output(id),
            &node.shape,
        );
    }
    found
}

/// Store a freshly prepared worker-local step recipe and ensure its output shape is prepared.
pub(crate) fn store_recipe<S>(
    buffers: &mut FileBuffers<S>,
    id: PlanNodeId,
    node: &BoundNode,
    mut step: PreparedStep,
) -> Result<Arc<PreparedStep>, OperatorFault>
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    let ordinal = crate::prepare::concepts::demands::service::plan_index(id).0;
    if let crate::kernels::concepts::recipe::types::BoundOperation::Select(selection) =
        &mut step.as_mut().data
    {
        crate::operator_catalog::concepts::select_execution::service::retain_answers(
            selection,
            &mut state.answers,
        );
    }
    if state.steps.len() <= ordinal {
        state.steps.resize_with(ordinal + 1, || None);
    }
    let Some(slot) = state.steps.get_mut(ordinal) else {
        return Err(OperatorFault::NotRun);
    };
    let bound = Arc::new(step);
    *slot = Some(Arc::clone(&bound));
    let _slot = crate::run::concepts::writers::service::ensure_output_slot(
        &mut buffers.store,
        state,
        crate::run::types::WriterSlot::Output(id),
        &node.shape,
    );
    Ok(bound)
}

/// Count rows produced by an evaluation output before publishing it into the frame.
pub(crate) fn output_rows<S>(
    buffers: &FileBuffers<S>,
    output: &NodeTable<TableHandle<S::Table>>,
) -> RowCount
where
    S: Tables,
{
    match output {
        NodeTable::Materialized(value) => buffers.store.read(value.as_ref()).rows(),
        NodeTable::Absent | NodeTable::Empty => 0.into(),
    }
}

/// Release temporary tables accumulated since `mark`.
pub(crate) fn release_temporaries<S>(buffers: &mut FileBuffers<S>, mark: Count)
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    for owned in state.temporaries.drain(usize::from(mark)..) {
        buffers.store.release(owned);
    }
}

/// Build the single `ROWS_OUT` instrumentation count payload.
fn rows_out_count(count: RowCount) -> [MeasurementCount; 1] {
    [MeasurementCount {
        name: crate::run::constants::ROWS_OUT.into(),
        value: u64::try_from(usize::from(count)).unwrap_or(u64::MAX).into(),
    }]
}

/// Finalize a completed kernel evaluation by installing its output and updating run counts.
fn commit_output<D, S, P, R>(
    run: crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: PlanNodeId,
    lifetime: StepScope,
    answer: Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    D: EvaluateServicePort,
    S: Tables,
{
    answer?;
    if matches!(run.output, NodeTable::Absent) {
        return Err(OperatorFault::NotRun);
    }
    run.driver.install(run.buffers, node, run.output, lifetime);
    counted(run.buffers, node);
    Ok(())
}

/// Maximum cell count (`rows * width.max(1)`) retained until `request_ended` for cross-file
/// single-consumer intermediates so caller-side small-node reuse memos can still inspect them.
const CROSS_FILE_RELEASE_MIN_CELLS: usize = 128;

/// Release materialized single-consumer intermediate tables whose sole consumer is `node` (and
/// which are not protected) once `node` has completed and dropped its frame readers.
///
/// In `RunPhase::File(_)` only file-local intermediates (`StepScope::PerFile`) are released from
/// `state.frame`; request-wide constants stay alive across files. In `RunPhase::AfterLastFile(_)`
/// all evaluated nodes reside in `state.constants`, so unprotected owned single-consumer
/// intermediates larger than `CROSS_FILE_RELEASE_MIN_CELLS` are released promptly instead of
/// accumulating until `request_ended`, while tiny tables (`<= 128` cells) remain available for
/// request-end reuse memoization.
fn release_single_consumers<S>(
    program: &PreparedProgram,
    node: PlanNodeId,
    phase: &RunPhase<'_>,
    buffers: &mut FileBuffers<S>,
) where
    S: Tables,
{
    if program.as_ref().emission != crate::prepare::types::EmissionMode::Declared {
        return;
    }
    let Ok(bound) = bound_node(program, node) else {
        return;
    };
    let cross_file = matches!(phase, RunPhase::AfterLastFile(_));
    let state = &mut buffers.scratch;
    for &input in &bound.inputs {
        if input == node || state.protected.contains(&input) {
            continue;
        }
        let ordinal = crate::prepare::concepts::demands::service::plan_index(input).0;
        let Some(producer) = program.as_ref().nodes.get(ordinal) else {
            continue;
        };
        if producer.consumers != crate::prepare::types::Consumers::Single {
            continue;
        }
        if cross_file {
            let should_release = match state.constants.get(&input) {
                Some(NodeTable::Materialized(TableHandle::Owned(table))) => {
                    let reader = buffers.store.read(table);
                    usize::from(reader.rows()).saturating_mul(usize::from(reader.width()).max(1))
                        > CROSS_FILE_RELEASE_MIN_CELLS
                }
                _ => false,
            };
            if should_release
                && let Some(NodeTable::Materialized(TableHandle::Owned(table))) =
                    state.constants.remove(&input)
            {
                buffers.store.release(table);
            }
            continue;
        }
        if producer.lifetime != StepScope::PerFile {
            continue;
        }
        let slot_idx = usize::try_from(
            crate::run::concepts::inputs::service::frame_slot_of(
                &state.coloring,
                &state.protected,
                input,
            )
            .0,
        )
        .unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get_mut(slot_idx)
            && entry.owner == input
            && matches!(entry.value, NodeTable::Materialized(_))
            && let NodeTable::Materialized(handle) =
                std::mem::replace(&mut entry.value, NodeTable::Absent)
        {
            entry.owner = PlanNodeId::from(u32::MAX);
            if let TableHandle::Owned(table) = handle {
                buffers.store.release(table);
            }
        }
    }
}

/// Count materialized output rows after an evaluation attempt for run-level instrumentation.
fn published_rows<S>(
    buffers: &FileBuffers<S>,
    node: PlanNodeId,
    outcome: &Result<(), OperatorFault>,
) -> RowCount
where
    S: Tables,
{
    match (outcome.is_ok(), rows(buffers, node)) {
        (true, NodeRows::Materialized(reader)) => reader.rows(),
        _ => 0.into(),
    }
}

/// Evaluate one demanded node inside `Run::run` or `Run::as_of_excluding`.
macro_rules! evaluate_demanded {
    ($self:expr, $program:expr, $node:expr, $buffers:expr, $inputs:expr, $resources:expr, $excluded:expr) => {{
        let excluded: Option<&[CellWord]> = $excluded;
        let start = instruments_of($self).enter(crate::run::constants::RUN.into());
        let mark = Count::from($buffers.scratch.temporaries.len());
        let mut evaluated = false;
        let outcome = (|| -> Result<(), OperatorFault> {
            if excluded.is_none() && !matches!(stored($buffers, $node), NodeTable::Absent) {
                return Ok(());
            }
            evaluated = true;
            let bound = bound_node($program, $node).map_err(|_err| OperatorFault::NotRun)?;
            let lifetime = node_lifetime(bound, &$inputs.phase());
            if let Some(fault) = &bound.fault {
                return Err(fault.clone());
            }
            if stops_of($self).stopped($program, $node, $buffers, $inputs, $resources)
                == StopAnswer::Empty
            {
                $self.install($buffers, $node, NodeTable::Empty, lifetime);
                return Ok(());
            }
            if excluded.is_none()
                && let Some(output) = stops_of($self)
                    .prefix()
                    .try_materialize($program, $node, $buffers, $inputs, $resources)?
            {
                let output = match output {
                    NodeTable::Materialized(table) => {
                        NodeTable::Materialized(TableHandle::Owned(table))
                    }
                    NodeTable::Empty => NodeTable::Empty,
                    NodeTable::Absent => NodeTable::Absent,
                };
                $self.install($buffers, $node, output, lifetime);
                counted($buffers, $node);
                return Ok(());
            }
            let frame_slots = [const { std::cell::OnceCell::new() }; 2];
            let primary_reader = if let Some(producer) =
                crate::stops::service::frame_gate($program, $node)
            {
                let reader = if let Some(source) =
                    lent_relation($program, producer, $buffers, &$inputs.phase())
                {
                    if $buffers.scratch.fills.contains(&source.relation) {
                        read_filled_fact($buffers, $inputs, source, &frame_slots[0])?
                    } else {
                        let fill = instruments_of($self).enter(crate::run::constants::FILL.into());
                        let filled = fill_and_read_fact(
                            $buffers,
                            $inputs,
                            $resources,
                            source,
                            &frame_slots[0],
                        );
                        let rows_filled = filled.as_ref().map_or(
                            RowCount::from(0),
                            ryo_table::stored_read::interface::StoredReadServicePort::rows,
                        );
                        instruments_of($self).leave(fill, &rows_out_count(rows_filled));
                        filled?
                    }
                } else {
                    $self.run($program, producer, $buffers, $inputs, $resources)?;
                    match table($buffers, producer) {
                        NodeTable::Empty => {
                            $self.install($buffers, $node, NodeTable::Empty, lifetime);
                            counted($buffers, $node);
                            return Ok(());
                        }
                        NodeTable::Absent => return Err(OperatorFault::NotRun),
                        NodeTable::Materialized(tbl) => {
                            read_held(&$buffers.store, &frame_slots[0], tbl)?
                        }
                    }
                };
                if usize::from(reader.rows()) == 0 {
                    $self.install($buffers, $node, NodeTable::Empty, lifetime);
                    counted($buffers, $node);
                    return Ok(());
                }
                Some(reader)
            } else {
                None
            };
            let step = if let Some(found) = cached_recipe($buffers, $node, bound) {
                found
            } else {
                let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
                let built = kernels_of($self).prepare(
                    $program,
                    $node,
                    &shapes,
                    $inputs.kind_words(),
                    $resources.symbols(),
                )?;
                store_recipe($buffers, $node, bound, built)?
            };
            let kernel_start = instruments_of($self).enter(
                crate::run::types::OperatorsPoint::Kernel(step.as_ref().as_ref().name).into(),
            );
            let mut run =
                crate::kernels::types::KernelRun::from(crate::kernels::types::Evaluation {
                    driver: $self,
                    program: $program,
                    node: $node,
                    buffers: $buffers,
                    inputs: $inputs,
                    resources: $resources,
                    excluded,
                    frame_slots: &frame_slots,
                    primary_reader,
                    rows_in: 0_u64.into(),
                    output: NodeTable::Absent,
                });
            let answer = kernels_of($self).kernel(&step, &mut run);
            let run = crate::kernels::types::Evaluation::from(run);
            let rows_out = output_rows(run.buffers, &run.output);
            instruments_of($self).leave(
                kernel_start,
                &[
                    MeasurementCount {
                        name: crate::run::constants::ROWS_IN.into(),
                        value: run.rows_in,
                    },
                    rows_out_count(rows_out)[0],
                ],
            );
            commit_output(run, $node, lifetime, answer)
        })();
        release_temporaries($buffers, mark);
        if evaluated && excluded.is_none() && outcome.is_ok() {
            let phase = $inputs.phase();
            release_single_consumers($program, $node, &phase, $buffers);
        }
        let count = published_rows($buffers, $node, &outcome);
        instruments_of($self).leave(start, &rows_out_count(count));
        outcome
    }};
}

impl<Store: Tables, K: Kernels<Store>, T: Stops<Store>, I: Instruments> Run<Store>
    for crate::run::service::RunService<K, T, I>
{
    type Prefix = T::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        stops_of(self).prefix()
    }
    fn run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<Store>,
        inputs: &mut impl PlanInputs<Store>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        evaluate_demanded!(self, program, node, buffers, inputs, resources, None)
    }

    fn as_of_excluding(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        buffers: &mut FileBuffers<Store>,
        inputs: &mut impl PlanInputs<Store>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        if !matches!(
            crate::prepare::service::call(program, node),
            crate::operator_catalog::types::OperatorCall::AsOf(_)
        ) {
            return Err(OperatorFault::WrongOperation);
        }
        evaluate_demanded!(
            self,
            program,
            node,
            buffers,
            inputs,
            resources,
            Some(excluded_files)
        )
    }
}
