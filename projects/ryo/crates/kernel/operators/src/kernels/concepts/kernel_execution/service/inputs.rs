//! Resolve the current node’s inputs and upstream pulls.
use super::{ExecutionRun, KernelExecutionService};
use crate::fact_reader::interface::FactReaderServicePort as _;
use crate::fact_selection::interface::FactSelectionServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::execute::schema::{
    AntiPhase, ExecuteNodeDemand, KernelProgress, KernelState, PrimaryCount, PrimaryReadiness,
    PulledReaders,
};
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort;
use crate::kernels::concepts::keyed::schema::{PairProbePhase, PendingPairFrame};
use crate::observation::interface::ObservationServicePort;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::input_reader::interface::InputReaderServicePort as _;
use crate::run::concepts::inputs::schema::InputCount;
use crate::run_driver::interface::RunDriverServicePort;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::types::Evaluation;

use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::inputs::types::ResolvedInput;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::types::NodeTable;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

impl<'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order> KernelInputsServicePort<'r, Store, I>
    for KernelExecutionService<
        ExecutionRun<'_, I, O, Eval, Resolver, Native, Order, Evaluation<'r, D, Store, P, R>>,
    >
where
    D: RunDriverServicePort<Store>,
    Eval: NodePublicationServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    fn take_primary(&mut self) -> Result<Store::Reader<'r>, OperatorFault> {
        self.0
            .run
            .primary_reader
            .take()
            .ok_or(OperatorFault::MissingInput)
    }

    /// Open an already-materialized or non-node input `(owner, ordinal)` into `slot`.
    fn pull_ready<'t>(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t OnceCell<Store::Table>,
    ) -> Result<Store::Reader<'t>, OperatorFault>
    where
        Store: 't,
    {
        let resolved = Resolver::Reader::from((self.0.resolver, &mut *self.0.run))
            .resolve_input(owner, ordinal, slot)?;
        match resolved {
            ResolvedInput::Ready(reader) => Ok(reader),
            ResolvedInput::Fact(fact) => {
                let reader = <D::Facts as FactSelectionServicePort>::Session::from((
                    self.0.run.driver.fact_reader(),
                    FrameLoan(&mut *self.0.run.buffers),
                    &mut *self.0.run.inputs,
                    &mut *self.0.run.resources,
                ))
                .read_fact(fact, slot)?;
                self.0.run.rows_in = InputCount::from((self.0.run.rows_in, reader.rows())).0;
                Ok(reader)
            }
            ResolvedInput::Node(producer) => {
                Resolver::Reader::from((self.0.resolver, &mut *self.0.run))
                    .open_node_input(owner, ordinal, producer, slot)
            }
        }
    }

    /// Pull all `0..handles.len()` already-materialized inputs of `owner` into `handles`.
    fn pull_all<'t>(
        &mut self,
        owner: PlanNodeId,
        handles: &'t [OnceCell<Store::Table>],
    ) -> Result<PulledReaders<Store::Reader<'t>>, OperatorFault>
    where
        Store: 't,
    {
        let mut readers = Vec::with_capacity(handles.len());
        for (ord, slot) in handles.iter().enumerate() {
            readers.push(self.pull_ready(owner, ord.into(), slot)?);
        }
        Ok(PulledReaders(readers))
    }

    /// Ensure `run.primary_reader` is open and counted for `(owner, ordinal)`, or request its node.
    fn ensure_primary(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        state: &mut KernelState<'_, Store, I>,
    ) -> Result<ExecuteNodeDemand, OperatorFault> {
        if let Some(reader) = self.0.run.primary_reader.as_ref() {
            if state.primary_counted == PrimaryCount::Pending {
                self.0.run.rows_in = InputCount::from((self.0.run.rows_in, reader.rows())).0;
                state.primary_counted = PrimaryCount::Counted;
            }
            return Ok(ExecuteNodeDemand::Ready);
        }
        if let Some(id) = self.missing_node(owner, ordinal)? {
            return Ok(ExecuteNodeDemand::NeedNode(id));
        }
        let slot = &self.0.run.frame_slots[0];
        self.0.run.primary_reader = Some(self.pull_ready(owner, ordinal, slot)?);
        state.primary_counted = PrimaryCount::Counted;
        Ok(ExecuteNodeDemand::Ready)
    }

    /// Ensure a non-empty primary input, returning `Suspended(NeedNode | Done)` if suspended or empty.
    fn ensure_nonempty_primary(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        state: &mut KernelState<'_, Store, I>,
    ) -> Result<PrimaryReadiness, OperatorFault> {
        if let ExecuteNodeDemand::NeedNode(id) = self.ensure_primary(owner, ordinal, state)? {
            return Ok(PrimaryReadiness::Suspended(KernelProgress::NeedNode(id)));
        }
        if self
            .0
            .run
            .primary_reader
            .as_ref()
            .is_some_and(|reader| usize::from(reader.rows()) == 0)
        {
            self.0.run.output = NodeTable::Empty;
            return Ok(PrimaryReadiness::Suspended(KernelProgress::Done));
        }
        Ok(PrimaryReadiness::Ready)
    }

    /// Close any open antijoin probe span stored in `state`.
    fn leave_probe(&mut self, state: &mut KernelState<'_, Store, I>) {
        if let Some(span) = state.probe_span.take() {
            self.0.kit.leave(span, &[]);
        }
    }
}

impl<'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
    KernelExecutionService<
        ExecutionRun<'_, I, O, Eval, Resolver, Native, Order, Evaluation<'r, D, Store, P, R>>,
    >
where
    Eval: NodePublicationServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort,
    D: RunDriverServicePort<Store>,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Release pending antijoin and probe tables and close any open probe span on error.
    pub(super) fn release_aborted_state(&mut self, mut state: KernelState<'_, Store, I>) {
        if let Some(AntiPhase::Unwind {
            current: Some(owned),
        }) = state.anti_phase.take()
        {
            self.0.run.buffers.store.release(owned);
        }
        for frame in state.anti_stack.0.drain(..) {
            self.0.run.buffers.store.release(frame.left);
        }
        if let Some(mut probe) = state.pair_probe.take() {
            match probe.phase.take() {
                Some(PairProbePhase::Unwind {
                    current: Some(owned),
                }) => {
                    self.0.run.buffers.store.release(owned);
                }
                Some(PairProbePhase::RunSubgraph { subgraph_nodes, .. }) => {
                    self.clear_temporary_subgraph(subgraph_nodes);
                }
                Some(PairProbePhase::Descend { .. } | PairProbePhase::Unwind { current: None })
                | None => {}
            }
            for frame in probe.stack.drain(..) {
                match frame {
                    PendingPairFrame::Select {
                        filtered_source, ..
                    } => self.0.run.buffers.store.release(filtered_source),
                    PendingPairFrame::Anti { filtered_left, .. } => {
                        self.0.run.buffers.store.release(filtered_left);
                    }
                }
            }
        }
        self.leave_probe(&mut state);
    }
}
