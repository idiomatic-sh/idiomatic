//! Advance the active operator or roll back its incomplete work.
use super::{ExecutionRun, GraphReads, KernelExecutionService, Keyed, Restr, Seeded, Std};
use crate::compare::types::FunctionMapping;
use crate::kernels::concepts::{
    base_kernel::interface::BaseKernelServicePort as _,
    execute::{
        interface::{ExecuteServicePort, ExecuteSessionServicePort as _},
        schema::{
            AntiPhase, ExecuteNodeDemand, KernelDispatch, KernelProgress, KernelState, PairBuckets,
            PairPartner, PrimaryCount, PrimaryReadiness, PullRequest, RestrictedTable,
        },
    },
    graph_index_binding::interface::{GraphIndexBindingServicePort, GraphIndexServicePort as _},
    kernel_dispatch::interface::KernelDispatchServicePort,
    kernel_inputs::interface::KernelInputsServicePort as _,
    kernel_projection::interface::{
        KernelProjectionServicePort, KernelProjectionSessionServicePort as _,
    },
    keyed::{
        interface::{KeyedProbeServicePort as _, KeyedServicePort},
        schema::{Form, ProbePlan, ProbeTarget, RestrictedTarget, SelectProbe},
    },
    ordered_sets::types::RightAccess,
    ordered_sets_binding::interface::{
        OrderedAlignedSetsServicePort as _, OrderedAntiOwnedServicePort as _,
        OrderedPairSetsServicePort as _, OrderedSetsBindingServicePort,
        OrderedUnionServicePort as _,
    },
    paired_binding::interface::PairedBindingServicePort,
    partner_probe::interface::PartnerProbeServicePort as _,
    physical_bindings::interface::PhysicalBindingsServicePort as _,
    recipe::types::BoundOperation,
    restricted::interface::RestrictedServicePort as _,
    restricted_binding::interface::RestrictedBindingServicePort,
    scan_bindings::interface::ScanBindingsServicePort as _,
    seeded_projection::interface::SeededProjectionServicePort as _,
    seeded_projection_binding::interface::SeededProjectionBindingServicePort,
    select_order::interface::SelectOrderServicePort,
    selection_access::schema::{SeedCandidate, SeededTarget},
    selection_worker::interface::SelectionWorkerServicePort,
    step_policies::interface::StepPoliciesServicePort,
    unary_binding::interface::UnaryBindingServicePort as _,
    worker_policies::interface::WorkerPoliciesServicePort,
};
use crate::kernels::{schema::Destinations, types::Evaluation};
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::{
    collections::operators::{select::types::Selection, union::types::UnionSource},
    concepts::{
        output_binding::interface::BaseOutputServicePort,
        select_execution::schema::{Fallibility, SeedJoin},
    },
    errors::OperatorFault,
    types::{AntijoinArguments, SelectArguments},
};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, Producer};
use crate::run::{
    concepts::{
        frame_accounting::interface::FrameAccountingServicePort as _,
        inputs::{interface::InputsServicePort, schema::StorageTable},
        native_keyed::{interface::NativeKeyedServicePort, schema::BucketedScan},
        native_probe::interface::NativeProbeServicePort as _,
        node_publication::interface::NodePublicationServicePort,
        worker_output::types::WrittenTable,
        writer_store::interface::WriterStoreServicePort as _,
        writers::interface::{WriterSessionServicePort as _, WritersServicePort},
    },
    types::{NodeRows, NodeTable, RunPhase},
};
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort as _;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use crate::{
    file_resources::interface::FileResourcesServicePort, frame_owner::types::FrameLoan,
    kernel_prepare::interface::KernelPrepareServicePort, kernel_prepare::types::PreparedStep,
};
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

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
    O: ObservationServicePort
        + KernelPrepareServicePort
        + WorkerPoliciesServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    D: RunDriverServicePort<Store>,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Run a standard operator over its primary and stack-held extra readers.
    fn step_standard(
        &mut self,
        node: &'r BoundNode,
        step: &PreparedStep,
        primary_ordinal: Option<SourceOrdinal>,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.0.run.node;
        if let Some(prim) = primary_ordinal
            && let ExecuteNodeDemand::NeedNode(id) = self.ensure_primary(owner, prim, state)?
        {
            return Ok(KernelProgress::NeedNode(id));
        }
        if let Some(id) = self.missing_standard_node(node, &mut state.axis_plan)? {
            return Ok(KernelProgress::NeedNode(id));
        }
        let axis_plan = super::standard_axis_plan(node, state.axis_plan)?;
        let primary = Option::take(&mut self.0.run.primary_reader);
        let slots = [const { OnceCell::new() }; 3];
        let mut extras: [Option<Store::Reader<'_>>; 3] = [None, None, None];
        let policies = self.0.owner.policies();
        loop {
            let args = (
                policies.standard_dispatch().step_policy(),
                policies,
                &mut *self.0.run,
                primary.as_ref(),
                extras,
            );
            let ordinal = match <Std<O> as ExecuteServicePort>::Session::from(args)
                .next_pull(axis_plan, node)?
            {
                PullRequest::Ready => break,
                PullRequest::Primary(_) => return Err(OperatorFault::MissingInput),
                PullRequest::Standard(ordinal) => ordinal,
            };
            if let Some(id) = self.missing_node(owner, ordinal)? {
                self.0.run.primary_reader = primary;
                return Ok(KernelProgress::NeedNode(id));
            }
            let (slot, extra) = slots
                .iter()
                .zip(&mut extras)
                .find(|(_, reader)| reader.is_none())
                .ok_or(OperatorFault::MissingInput)?;
            *extra = Some(self.pull_ready(owner, ordinal, slot)?);
        }
        let args = (
            policies.standard_dispatch().step_policy(),
            policies,
            &mut *self.0.run,
            primary.as_ref(),
            extras,
        );
        <Std<O> as ExecuteServicePort>::Session::from(args).run_standard(axis_plan, node, step)?;
        Ok(KernelProgress::Done)
    }

    /// Run a seeded closure projection when eligible and the closure has not yet run.
    fn step_select_seeded(
        &mut self,
        owner: PlanNodeId,
        target: &SeededTarget<'_>,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<KernelProgress, OperatorFault> {
        if let PrimaryReadiness::Suspended(done) =
            self.ensure_nonempty_primary(owner, 0.into(), state)?
        {
            return Ok(done);
        }
        if let Some(id) = self.missing_node(target.closure_id, 0.into())? {
            return Ok(KernelProgress::NeedNode(id));
        }
        let driving = self.take_primary()?;
        let e_slot = OnceCell::new();
        let edges = self.pull_ready(target.closure_id, 0.into(), &e_slot)?;
        let policies = self.0.owner.policies();
        let graph = policies.scans().single_source().graph_reads();
        let destination = <GraphReads<O> as GraphIndexBindingServicePort>::Index::from((
            graph,
            &edges,
            &mut self.0.run.buffers.scratch.graph,
        ))
        .index_graph(
            target.endpoints,
            &[],
            target.edge_shape,
            Destinations::Reachable,
        )?;
        let buffers = &mut *self.0.run.buffers;
        let out = <O::Writers as WritersServicePort>::Session::from((
            policies.writers(),
            FrameLoan(&mut *buffers),
        ))
        .writer(owner, driving.rows())?;
        let table = <Seeded<O> as SeededProjectionBindingServicePort>::Session::from((
            policies.seeded(),
            &driving,
            graph,
            &destination,
            &mut buffers.scratch.graph,
            &mut buffers.store,
            out,
        ))
        .project_seed(&target.projection)?;
        self.0.run.output = buffers
            .store
            .publish_output(WrittenTable::Materialized(table));
        Ok(KernelProgress::Done)
    }

    /// Unwind one pending outer antijoin frame, returning `NeedNode` if a fallback input is missing.
    fn unwind_anti_stack_frame(
        &mut self,
        frame_id: PlanNodeId,
        current: Option<Store::Table>,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<ExecuteNodeDemand, OperatorFault> {
        if current.is_none()
            && let Some(id) = self.missing_node(frame_id, 1.into())?
        {
            state.anti_phase = Some(AntiPhase::Unwind { current });
            return Ok(ExecuteNodeDemand::NeedNode(id));
        }
        let slot = OnceCell::new();
        let fallback = current
            .is_none()
            .then(|| self.pull_ready(frame_id, 1.into(), &slot))
            .transpose()?;
        let Some(frame) = state.anti_stack.0.pop() else {
            return Err(OperatorFault::NotRun);
        };
        let restricted = self.0.owner.policies().restricted();
        let result = if let Some(right) = current {
            let next = {
                let reader = self.0.run.buffers.store.read(&right);
                let args = (
                    restricted,
                    self.0.owner,
                    &mut *self.0.run.buffers,
                    &[reader][..],
                );
                <Restr<O> as RestrictedBindingServicePort>::Session::from(args)
                    .unwind_anti_frame(frame)
            };
            self.0.run.buffers.store.release(right);
            next
        } else {
            let args = (
                restricted,
                self.0.owner,
                &mut *self.0.run.buffers,
                fallback.as_slice(),
            );
            <Restr<O> as RestrictedBindingServicePort>::Session::from(args).unwind_anti_frame(frame)
        };
        state.anti_phase = Some(AntiPhase::Unwind {
            current: Some(result?),
        });
        Ok(ExecuteNodeDemand::Ready)
    }
}

impl<'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
    KernelDispatchServicePort<'r, Store, I>
    for KernelExecutionService<
        ExecutionRun<'_, I, O, Eval, Resolver, Native, Order, Evaluation<'r, D, Store, P, R>>,
    >
where
    Eval: NodePublicationServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort
        + KernelPrepareServicePort
        + WorkerPoliciesServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    D: RunDriverServicePort<Store>,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Advance a two-source `Call::Select` with native keyed and bucket-scan shortcuts.
    fn step_select_pair(
        &mut self,
        node: &'r BoundNode,
        select: &Selection,
        args: &SelectArguments,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.0.run.node;
        let condition = &select.condition;
        let partner = *state.pair_ordinal.get_or_insert_with(|| {
            self.0.order.choose_pair_partner(
                self.0.run.program,
                node,
                &self.0.run.buffers.scratch.fills,
                condition.into(),
                &args.probe,
            )
        });
        let kept_ord = self.0.order.kept_ordinal(partner);
        if self.0.run.primary_reader.is_none() {
            let primary_slot = &self.0.run.frame_slots[0];
            match Native::Probe::from((self.0.native, &mut *self.0.run)).select_bucket(
                kept_ord,
                condition.into(),
                primary_slot,
            )? {
                BucketedScan::Matched(bucketed) => {
                    self.0.run.primary_reader = Some(bucketed.reader);
                    state.primary_counted = PrimaryCount::Counted;
                    state.primary_bucket = Some(bucketed.column);
                }
                BucketedScan::Empty => {
                    self.0.run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                BucketedScan::Declined => {}
            }
        }
        if let PrimaryReadiness::Suspended(done) =
            self.ensure_nonempty_primary(owner, kept_ord, state)?
        {
            return Ok(done);
        }
        let (matched, partner_bucket) =
            match self.resolve_pair_partner(node, select, partner, state)? {
                PairPartner::Ready { reader, bucket } => (reader, bucket),
                PairPartner::Suspend(other) => return Ok(other),
            };
        let kept = self.take_primary()?;
        if usize::from(matched.rows()) == 0 {
            self.0.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let order = self.0.order;
        let sources = order.order_pair_readers(partner, kept, matched);
        let bucketed = order.order_pair_readers(partner, state.primary_bucket, partner_bucket);
        let reaches = if matches!(self.0.run.inputs.phase(), RunPhase::AfterLastFile(_)) {
            let slots = &self.0.run.frame_slots;
            let tables = order.order_pair_readers(partner, slots[0].get(), slots[1].get());
            self.select_candidate_reaches(&select.candidates, &tables)
        } else {
            [KeyReach::EveryPiece; 2]
        };
        let proj = (self.projection_policy(), sources.as_slice());
        <Self as KernelProjectionServicePort<Store>>::Session::from(proj).finish_select_readers(
            select,
            args,
            PairBuckets(bucketed),
            reaches,
        )
    }

    /// Advance `Call::Select` (seeded closure, paired probe, or general multi-source).
    fn step_select(
        &mut self,
        node: &'r BoundNode,
        step: &PreparedStep,
        args: &SelectArguments,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.0.run.node;
        let BoundOperation::Select(select) = &step.0.data else {
            return Err(OperatorFault::Unbound);
        };
        let candidate = SeedCandidate(self.0.run.program, node, SeedJoin(step, args));
        let frame = &*self.0.run.buffers;
        if let Some(target) = Option::<SeededTarget<'_>>::from(candidate)
            && !frame.scratch.protected.contains(&target.closure_id)
            && matches!(NodeRows::from((frame, target.closure_id)), NodeRows::Absent)
        {
            return self.step_select_seeded(owner, &target, state);
        }
        // Native probes check authored calls. A remapping may introduce a fault
        // before the kind or join key, requiring the general read path.
        let native = matches!(O::Selection::MAPPING, FunctionMapping::Identity)
            || Fallibility::from((&select.condition, self.0.owner.selected_functions()))
                == Fallibility::Pure;
        if native && node.source_shapes.len() == 2 {
            return self.step_select_pair(node, select, args, state);
        }
        if native && node.source_shapes.len() == 1 {
            let slot = OnceCell::new();
            let (source, bucket_col) = match Native::Probe::from((self.0.native, &mut *self.0.run))
                .select_bucket(0.into(), (&select.condition).into(), &slot)?
            {
                BucketedScan::Matched(bucketed) => (bucketed.reader, Some(bucketed.column)),
                BucketedScan::Empty => {
                    self.0.run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                BucketedScan::Declined => {
                    if let Some(id) = self.missing_node(owner, 0.into())? {
                        return Ok(KernelProgress::NeedNode(id));
                    }
                    (self.pull_ready(owner, 0.into(), &slot)?, None)
                }
            };
            if usize::from(source.rows()) == 0 {
                self.0.run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            let reaches = if matches!(self.0.run.inputs.phase(), RunPhase::AfterLastFile(_)) {
                self.select_candidate_reaches(&select.candidates, &[slot.get(), None])
            } else {
                [KeyReach::EveryPiece; 2]
            };
            let sources = [source];
            let proj = (self.projection_policy(), sources.as_slice());
            return <Self as KernelProjectionServicePort<Store>>::Session::from(proj)
                .finish_select_readers(select, args, PairBuckets([bucket_col, None]), reaches);
        }
        let count = node.source_shapes.len();
        if let Some(id) = self.first_missing_node(owner, (0..count).map(SourceOrdinal::from))? {
            return Ok(KernelProgress::NeedNode(id));
        }
        let handles: Vec<_> = std::iter::repeat_with(OnceCell::new).take(count).collect();
        let sources = self.pull_all(owner, &handles)?;
        let proj = (self.projection_policy(), sources.as_slice());
        <Self as KernelProjectionServicePort<Store>>::Session::from(proj).finish_select_readers(
            select,
            args,
            PairBuckets([None, None]),
            [KeyReach::EveryPiece; 2],
        )
    }

    /// Execute one probe step of `step_antijoin`, returning `NeedNode` if suspended.
    fn probe_one_anti(
        &mut self,
        cur_owner: PlanNodeId,
        cur_args: &'r AntijoinArguments,
        left_table: &Store::Table,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<ExecuteNodeDemand, OperatorFault> {
        let active = state
            .anti_stack
            .0
            .last()
            .map_or(left_table, |frame| &frame.left);
        let ProbePlan::Keyed(ProbeTarget {
            id,
            node,
            form,
            column,
            keys,
        }) = <Keyed<O> as KeyedServicePort>::Probe::from((
            self.0.owner.policies().scans().keyed(),
            &*self.0.run.buffers,
            self.0.owner.policies().scans().partitions(),
        ))
        .probe_target(
            self.0.run.program,
            &self.0.run.inputs.phase(),
            cur_owner,
            cur_args,
            active,
        )?
        else {
            state.anti_phase = Some(AntiPhase::Unwind { current: None });
            return Ok(ExecuteNodeDemand::Ready);
        };
        let next_phase = match form {
            Form::Union(mapping) => {
                if let Some(missing) = self.first_missing_node(id, [0.into(), 1.into()])? {
                    return Ok(ExecuteNodeDemand::NeedNode(missing));
                }
                let (l_slot, r_slot) = (OnceCell::new(), OnceCell::new());
                let lhs = self.pull_ready(id, 0.into(), &l_slot)?;
                let rhs = self.pull_ready(id, 1.into(), &r_slot)?;
                let rt = RestrictedTarget {
                    id,
                    node,
                    column,
                    keys,
                };
                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.0.owner.policies().restricted(), self.0.owner, self.0.run.buffers, &[lhs, rhs]))
                        .apply_union_probe(rt, mapping)?
            }
            Form::Select(selection_key) => {
                let count = node.producers.len();
                if let Some(missing) =
                    self.first_missing_node(id, (0..count).map(SourceOrdinal::from))?
                {
                    return Ok(ExecuteNodeDemand::NeedNode(missing));
                }
                let handles = std::iter::repeat_with(OnceCell::new)
                    .take(count)
                    .collect::<Vec<_>>();
                let readers = self.pull_all(id, &handles)?;
                let probe = SelectProbe {
                    id,
                    node,
                    selection_key,
                    keys,
                };
                let ans = match <Self as KernelProjectionServicePort<Store>>::Session::from((
                    self.projection_policy(),
                    readers.as_slice(),
                ))
                .finish_restricted_select(probe, &handles)?
                {
                    RestrictedTable::Present(table) => {
                        self.count_run(id);
                        Some(table)
                    }
                    RestrictedTable::Absent => None,
                };
                AntiPhase::Unwind { current: ans }
            }
            Form::Anti(inner_args) => {
                if let Some(missing) = self.missing_node(id, 0.into())? {
                    return Ok(ExecuteNodeDemand::NeedNode(missing));
                }
                let whole_slot = OnceCell::new();
                let whole = self.pull_ready(id, 0.into(), &whole_slot)?;
                let rt = RestrictedTarget {
                    id,
                    node,
                    column,
                    keys,
                };
                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.0.owner.policies().restricted(), self.0.owner, self.0.run.buffers, &[whole]))
                        .apply_anti_probe(rt, inner_args, &mut state.anti_stack)?
            }
        };
        state.anti_phase = Some(next_phase);
        Ok(ExecuteNodeDemand::Ready)
    }

    /// Advance `Call::Antijoin` including iterative keyed right-producer probing and unwind.
    fn step_antijoin(
        &mut self,
        node: &BoundNode,
        args: &'r AntijoinArguments,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.0.run.node;
        if let PrimaryReadiness::Suspended(done) =
            self.ensure_nonempty_primary(owner, 0.into(), state)?
        {
            return Ok(done);
        }
        if state.probe_span.is_none() {
            state.probe_span = Some(
                self.0
                    .kit
                    .enter(crate::kernels::constants::ANTI_PROBE.into()),
            );
            state.anti_phase = Some(AntiPhase::Probe { owner, args });
        }
        let Some(left_table) = self.0.run.frame_slots[0].get() else {
            return Err(OperatorFault::NotRun);
        };
        loop {
            match state.anti_phase.take() {
                Some(AntiPhase::Probe {
                    owner: cur_owner,
                    args: cur_args,
                }) => {
                    if let ExecuteNodeDemand::NeedNode(id) =
                        self.probe_one_anti(cur_owner, cur_args, left_table, state)?
                    {
                        state.anti_phase = Some(AntiPhase::Probe {
                            owner: cur_owner,
                            args: cur_args,
                        });
                        return Ok(KernelProgress::NeedNode(id));
                    }
                }
                Some(AntiPhase::Unwind { current }) => {
                    if let Some(frame_id) = state.anti_stack.0.last().map(|frame| frame.id) {
                        if let ExecuteNodeDemand::NeedNode(id) =
                            self.unwind_anti_stack_frame(frame_id, current, state)?
                        {
                            return Ok(KernelProgress::NeedNode(id));
                        }
                        continue;
                    }
                    if let Some(owned) = current {
                        self.leave_probe(state);
                        let left = self.take_primary()?;
                        O::AntiOwnedSession::from((
                            self.0.owner.set_policy(),
                            (&mut *self.0.run, &left),
                        ))
                        .finish_anti_owned(node, args, owned)?;
                        return Ok(KernelProgress::Done);
                    }
                    if let Some(id) = self.missing_node(owner, 1.into())? {
                        state.anti_phase = Some(AntiPhase::Unwind { current: None });
                        return Ok(KernelProgress::NeedNode(id));
                    }
                    let slot = OnceCell::new();
                    let right = self.pull_ready(owner, 1.into(), &slot)?;
                    self.leave_probe(state);
                    let left = self.take_primary()?;
                    O::PairSession::from((
                        self.0.owner.set_policy(),
                        (&mut *self.0.run, &left, &right),
                    ))
                    .finish_antijoin(
                        node,
                        args,
                        slot.get()
                            .map_or(RightAccess::ReaderOnly, RightAccess::Table),
                    )?;
                    return Ok(KernelProgress::Done);
                }
                None => return Err(OperatorFault::NotRun),
            }
        }
    }

    /// Advance an N-ary `Call::Union` over two or more inputs in a single deduplicating pass.
    fn step_union(
        &mut self,
        node: &BoundNode,
        step: &PreparedStep,
        state: &mut KernelState<'_, Store, I>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.0.run.node;
        let count = node.producers.len();
        if count == 2 {
            if let ExecuteNodeDemand::NeedNode(id) = self.ensure_primary(owner, 0.into(), state)? {
                return Ok(KernelProgress::NeedNode(id));
            }
            if let Some(id) = self.missing_node(owner, 1.into())? {
                return Ok(KernelProgress::NeedNode(id));
            }
            let left = self.take_primary()?;
            let right = self.pull_ready(owner, 1.into(), &self.0.run.frame_slots[1])?;
            let non_empty: Vec<_> = [(0, left), (1, right)]
                .into_iter()
                .filter(|(_, reader)| usize::from(reader.rows()) > 0)
                .map(|(input, reader)| UnionSource {
                    input: input.into(),
                    reader,
                })
                .collect();
            if non_empty.is_empty() {
                self.0.run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            let args = (
                self.0.owner.set_policy(),
                (&mut *self.0.run, non_empty.as_slice()),
            );
            O::UnionSession::from(args).union_many(node, step)?;
            return Ok(KernelProgress::Done);
        }
        for ord in state.union_next..count {
            if let Some(id) = self.missing_node(owner, ord.into())? {
                state.union_next = ord;
                return Ok(KernelProgress::NeedNode(id));
            }
        }
        state.union_next = count;
        let active_ords: Vec<_> = (0..count)
            .filter(|&ord| {
                !matches!(node.producers.get(ord), Some(Producer::Node(id))
                    if matches!(StorageTable::from((&self.0.run.buffers.scratch, *id)).0, NodeTable::Empty))
            })
            .collect();
        if active_ords.is_empty() {
            self.0.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let handles: Vec<_> = std::iter::repeat_with(OnceCell::new)
            .take(active_ords.len())
            .collect();
        let mut non_empty = Vec::with_capacity(active_ords.len());
        for (&ord, slot) in active_ords.iter().zip(&handles) {
            let reader = self.pull_ready(owner, ord.into(), slot)?;
            if usize::from(reader.rows()) > 0 {
                non_empty.push(UnionSource {
                    input: ord.into(),
                    reader,
                });
            }
        }
        if non_empty.is_empty() {
            self.0.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let args = (
            self.0.owner.set_policy(),
            (&mut *self.0.run, non_empty.as_slice()),
        );
        O::UnionSession::from(args).union_many(node, step)?;
        Ok(KernelProgress::Done)
    }

    /// Advance one non-recursive step of kernel execution, returning `NeedNode` when an upstream run is needed.
    fn step_kernel(
        &mut self,
        node: &'r BoundNode,
        step: &PreparedStep,
        state: &mut KernelState<'r, Store, I>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.0.run.node;
        match KernelDispatch::try_from(&node.call)? {
            KernelDispatch::Base => {
                if let Some(id) = self.missing_node(owner, 0.into())? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let mark = self.0.run.buffers.scratch.temporaries.len().into();
                let slot = OnceCell::new();
                let rows = self.pull_ready(owner, 0.into(), &slot)?.rows();
                self.0.run.output = <O::Base as BaseOutputServicePort<_>>::Writer::from((
                    self.0.owner.output_policy(),
                    FrameLoan(&mut *self.0.run.buffers),
                ))
                .finish_base(slot, rows, mark)?
                .0;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Paired => {
                let first = *state.pair_ordinal.get_or_insert_with(|| {
                    let fills = &self.0.run.buffers.scratch.fills;
                    self.0
                        .order
                        .choose_paired_first(self.0.run.program, node, fills)
                });
                let second = self.0.order.kept_ordinal(first);
                if let PrimaryReadiness::Suspended(done) =
                    self.ensure_nonempty_primary(owner, first, state)?
                {
                    return Ok(done);
                }
                if let Some(id) = self.missing_node(owner, second)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let first_reader = self.take_primary()?;
                let second_reader = self.pull_ready(owner, second, &self.0.run.frame_slots[1])?;
                if usize::from(second_reader.rows()) == 0 {
                    self.0.run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                let [left, right] =
                    self.0
                        .order
                        .order_pair_readers(second, first_reader, second_reader);
                O::AlignedSession::from((
                    self.0.owner.set_policy(),
                    (&mut *self.0.run, &left, &right),
                ))
                .run_paired(node)?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Select(args) => self.step_select(node, step, args, state),
            KernelDispatch::Antijoin(args) => self.step_antijoin(node, args, state),
            KernelDispatch::RenderSyntax(args) => {
                if let ExecuteNodeDemand::NeedNode(id) =
                    self.ensure_primary(owner, 0.into(), state)?
                {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let source = self.take_primary()?;
                let start = self.0.kit.enter(crate::kernels::constants::RENDER.into());
                let policies = self.0.owner.policies();
                let session = (
                    policies.standard_dispatch().step_policy(),
                    policies,
                    &mut *self.0.run,
                    Some(&source),
                    [None; 3],
                );
                let answer =
                    <Std<O> as ExecuteServicePort>::Session::from(session).run_render(node, args);
                self.0.kit.leave(start, &[]);
                answer?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Union => self.step_union(node, step, state),
            KernelDispatch::Standard(primary_ordinal) => {
                self.step_standard(node, step, primary_ordinal, state)
            }
        }
    }

    /// Release pending antijoin resources and close any open probe span on error.
    fn abort_kernel(&mut self, state: KernelState<'_, Store, I>)
    where
        Store: Tables,
    {
        self.release_aborted_state(state);
    }
}
