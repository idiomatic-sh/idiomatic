//! Evaluate a demanded node and pull each physical or fused producer on first use.
use crate::kernels::interface::Kernels;
use crate::kernels::types::KernelRun;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{PlanNodeId, PreparedProgram, StepScope};
use crate::run::concepts::inputs::service::{FrameInput, frame_input, worker_step};
use crate::run::interface::{PlanInputs, Resources};
use crate::run::schema::{install, stored};
use crate::run::service::rows;
use crate::run::types::{FileBuffers, NodeRows, NodeTable, RunPhase};
use crate::stops::interface::Stops;
use crate::stops::types::StopAnswer;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::{CellWord, StoredRead as _, Tables};

/// Measure a recursive pull and report published row counts.
#[expect(
    clippy::too_many_arguments,
    reason = "evaluates one node using injected run collaborators and worker buffers"
)]
pub(crate) fn evaluate_node<S, K, T, I, P, R>(
    driver: &crate::run::service::RunService<K, T, I>,
    kernels: &K,
    stops: &T,
    instruments: &I,
    program: &PreparedProgram,
    node: PlanNodeId,
    buffers: &mut FileBuffers<S>,
    inputs: &mut P,
    resources: &mut R,
    excluded: Option<&[CellWord]>,
) -> Result<(), OperatorFault>
where
    S: Tables,
    K: Kernels<S>,
    T: Stops<S>,
    I: Instruments,
    P: PlanInputs<S>,
    R: Resources,
{
    let start = instruments.enter(crate::run::constants::RUN);
    let mark = buffers.as_ref().temporaries.len();
    let outcome = evaluate_body(
        driver,
        kernels,
        stops,
        instruments,
        program,
        node,
        buffers,
        inputs,
        resources,
        excluded,
    );
    let state = buffers.as_mut();
    for owned in state.temporaries.drain(mark..) {
        state.store.release(owned);
    }
    let rows = match (outcome.is_ok(), rows(buffers, node)) {
        (true, NodeRows::Materialized(reader)) => usize::from(reader.rows()),
        _ => 0,
    };
    instruments.leave(
        start,
        &[MeasurementCount {
            name: crate::run::constants::ROWS_OUT,
            value: u64::try_from(rows).unwrap_or(u64::MAX).into(),
        }],
    );
    outcome
}

/// Resolve early exits, request the worker recipe, and install the result.
#[expect(
    clippy::too_many_arguments,
    reason = "evaluates one node body using injected run collaborators and worker buffers"
)]
fn evaluate_body<S, K, T, I, P, R>(
    driver: &crate::run::service::RunService<K, T, I>,
    kernels: &K,
    stops: &T,
    instruments: &I,
    program: &PreparedProgram,
    node: PlanNodeId,
    buffers: &mut FileBuffers<S>,
    inputs: &mut P,
    resources: &mut R,
    excluded: Option<&[CellWord]>,
) -> Result<(), OperatorFault>
where
    S: Tables,
    K: Kernels<S>,
    T: Stops<S>,
    I: Instruments,
    P: PlanInputs<S>,
    R: Resources,
{
    if excluded.is_none() && !matches!(stored(buffers, node), NodeTable::Absent) {
        return Ok(());
    }
    let ordinal = crate::prepare::schema::plan_index(node).0;
    let bound = program
        .as_ref()
        .nodes
        .get(ordinal)
        .ok_or(OperatorFault::NotRun)?;
    let lifetime = match inputs.phase() {
        RunPhase::File(_) => bound.lifetime,
        RunPhase::AfterLastFile(_) => StepScope::CrossFile,
    };
    if let Some(fault) = &bound.fault {
        return Err(fault.clone());
    }
    if stops.stopped(program, node, buffers, inputs, resources) == StopAnswer::Empty {
        install(buffers, node, NodeTable::Empty, lifetime);
        return Ok(());
    }
    let frame_slots = [const { std::cell::OnceCell::new() }; 2];
    let primary_reader = match frame_input(
        driver,
        program,
        node,
        buffers,
        inputs,
        resources,
        &frame_slots[0],
    )? {
        FrameInput::Unopened => None,
        FrameInput::Ready(reader) => Some(reader),
        FrameInput::Empty => {
            install(buffers, node, NodeTable::Empty, lifetime);
            crate::run::schema::counted(buffers, node);
            return Ok(());
        }
    };
    let step = worker_step(kernels, program, node, buffers, inputs, resources)?;
    let start = instruments.enter(crate::kernels::constants::kernel_point(
        step.as_ref().as_ref().name,
    ));
    let mut run = KernelRun::from(crate::kernels::types::Evaluation {
        driver,
        program,
        node,
        buffers,
        inputs,
        resources,
        excluded,
        frame_slots: &frame_slots,
        primary_reader,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    });
    let answer = kernels.kernel(&step, &mut run);
    let run = crate::kernels::types::Evaluation::from(run);
    let rows_out = match &run.output {
        NodeTable::Materialized(value) => {
            usize::from(run.buffers.as_ref().store.read(value.as_ref()).rows())
        }
        NodeTable::Absent | NodeTable::Empty => 0,
    };
    instruments.leave(
        start,
        &[
            MeasurementCount {
                name: crate::run::constants::ROWS_IN,
                value: run.rows_in,
            },
            MeasurementCount {
                name: crate::run::constants::ROWS_OUT,
                value: u64::try_from(rows_out).unwrap_or(u64::MAX).into(),
            },
        ],
    );
    answer?;
    if matches!(run.output, NodeTable::Absent) {
        return Err(OperatorFault::NotRun);
    }
    install(run.buffers, node, run.output, lifetime);
    crate::run::schema::counted(run.buffers, node);
    Ok(())
}

impl<S: Tables, K: Kernels<S>, T: Stops<S>, I: Instruments> crate::run::interface::Run<S>
    for crate::run::service::RunService<K, T, I>
{
    fn run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        evaluate_node(
            self,
            crate::run::service::kernels_of(self),
            crate::run::service::stops_of(self),
            crate::run::service::instruments_of(self),
            program,
            node,
            buffers,
            inputs,
            resources,
            None,
        )
    }
    fn as_of_excluding(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputs<S>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        if !matches!(
            crate::prepare::service::call(program, node),
            crate::operator_catalog::types::OperatorCall::AsOf(_)
        ) {
            return Err(OperatorFault::WrongOperation);
        }
        evaluate_node(
            self,
            crate::run::service::kernels_of(self),
            crate::run::service::stops_of(self),
            crate::run::service::instruments_of(self),
            program,
            node,
            buffers,
            inputs,
            resources,
            Some(excluded_files),
        )
    }
}
