//! Evaluate a demanded node and pull each physical or fused producer on first use.
use crate::kernels::interface::Kernels;
use crate::kernels::types::KernelRun;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{PlanNodeId, PreparedProgram, StepScope};
use crate::run::concepts::inputs::service::{FrameInput, frame_input};
use crate::run::interface::{PlanInputs, Resources, RunDriver};
use crate::run::schema::FactSource;
use crate::run::service::{counted, fact, install, recipe, rows, stored};
use crate::run::types::{FileBuffers, NodeRows, NodeTable, RunPhase};
use crate::stops::interface::Stops;
use crate::stops::types::StopAnswer;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::{CellWord, StoredRead as _, Tables};

/// Measure a recursive pull and report published row counts.
#[cfg(test)]
pub(crate) fn evaluate_node<S, D, P, R>(
    driver: &D,
    program: &PreparedProgram,
    node: PlanNodeId,
    buffers: &mut FileBuffers<S>,
    inputs: &mut P,
    resources: &mut R,
    excluded: Option<&[CellWord]>,
) -> Result<(), OperatorFault>
where
    S: Tables,
    D: RunDriver<S>,
    P: PlanInputs<S>,
    R: Resources,
{
    driver.evaluate_node(program, node, buffers, inputs, resources, excluded)
}

impl<Store: Tables, K: Kernels<Store>, T: Stops<Store>, I: Instruments> RunDriver<Store>
    for crate::run::service::RunService<K, T, I>
{
    fn read_fact<'t>(
        &self,
        buffers: &mut FileBuffers<Store>,
        inputs: &mut impl PlanInputs<Store>,
        resources: &mut impl Resources,
        source: FactSource<'_>,
        slot: &'t std::cell::OnceCell<Store::Table>,
    ) -> Result<Store::Reader<'t>, OperatorFault>
    where
        Store: 't,
    {
        let instruments = crate::run::service::instruments_of(self);
        fact(
            buffers,
            inputs,
            resources,
            source,
            |point| instruments.enter(point.into()),
            |start, counts| instruments.leave(start, counts),
            slot,
        )
    }

    fn worker_step(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<Store>,
        inputs: &impl PlanInputs<Store>,
        resources: &mut impl Resources,
    ) -> Result<std::sync::Arc<crate::kernels::concepts::recipe::types::PreparedStep>, OperatorFault>
    {
        let ordinal =
            usize::try_from(u32::from(node)).map_err(|_cause| OperatorFault::MissingInput)?;
        let bound = program
            .as_ref()
            .nodes
            .get(ordinal)
            .ok_or(OperatorFault::MissingInput)?;
        let kernels = crate::run::service::kernels_of(self);
        recipe(buffers, node, bound, || {
            let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
            kernels.prepare(
                program,
                node,
                &shapes,
                inputs.kind_words(),
                resources.symbols(),
            )
        })
    }

    fn evaluate_node(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<Store>,
        inputs: &mut impl PlanInputs<Store>,
        resources: &mut impl Resources,
        excluded: Option<&[CellWord]>,
    ) -> Result<(), OperatorFault> {
        let instruments = crate::run::service::instruments_of(self);
        let start = instruments.enter(crate::run::constants::RUN.into());
        let mark = buffers.as_ref().temporaries.len();
        let outcome = self.evaluate_body(program, node, buffers, inputs, resources, excluded);
        let state = buffers.as_mut();
        for owned in state.temporaries.drain(mark..) {
            state.store.release(owned);
        }
        let count = match (outcome.is_ok(), rows(buffers, node)) {
            (true, NodeRows::Materialized(reader)) => usize::from(reader.rows()),
            _ => 0,
        };
        instruments.leave(
            start,
            &[MeasurementCount {
                name: crate::run::constants::ROWS_OUT,
                value: u64::try_from(count).unwrap_or(u64::MAX).into(),
            }],
        );
        outcome
    }

    fn evaluate_body(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<Store>,
        inputs: &mut impl PlanInputs<Store>,
        resources: &mut impl Resources,
        excluded: Option<&[CellWord]>,
    ) -> Result<(), OperatorFault> {
        if excluded.is_none() && !matches!(stored(buffers, node), NodeTable::Absent) {
            return Ok(());
        }
        let ordinal = crate::prepare::concepts::demands::service::plan_index(node).0;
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
        let stops = crate::run::service::stops_of(self);
        if stops.stopped(program, node, buffers, inputs, resources) == StopAnswer::Empty {
            install(buffers, node, NodeTable::Empty, lifetime);
            return Ok(());
        }
        let frame_slots = [const { std::cell::OnceCell::new() }; 2];
        let primary_reader = match frame_input(
            self,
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
                counted(buffers, node);
                return Ok(());
            }
        };
        let step = self.worker_step(program, node, buffers, inputs, resources)?;
        let instruments = crate::run::service::instruments_of(self);
        let kernel_start = instruments
            .enter(crate::run::types::OperatorsPoint::Kernel(step.as_ref().as_ref().name).into());
        let mut run = KernelRun::from(crate::kernels::types::Evaluation {
            driver: self,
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
        let kernels = crate::run::service::kernels_of(self);
        let answer = kernels.kernel(&step, &mut run);
        let run = crate::kernels::types::Evaluation::from(run);
        let rows_out = match &run.output {
            NodeTable::Materialized(value) => {
                usize::from(run.buffers.as_ref().store.read(value.as_ref()).rows())
            }
            NodeTable::Absent | NodeTable::Empty => 0,
        };
        instruments.leave(
            kernel_start,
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
        counted(run.buffers, node);
        Ok(())
    }
}

impl<Store: Tables, K: Kernels<Store>, T: Stops<Store>, I: Instruments>
    crate::run::interface::Run<Store> for crate::run::service::RunService<K, T, I>
{
    fn run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<Store>,
        inputs: &mut impl PlanInputs<Store>,
        resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        self.evaluate_node(program, node, buffers, inputs, resources, None)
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
        self.evaluate_node(
            program,
            node,
            buffers,
            inputs,
            resources,
            Some(excluded_files),
        )
    }
}
