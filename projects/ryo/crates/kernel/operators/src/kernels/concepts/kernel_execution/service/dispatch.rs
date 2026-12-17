//! Advance the active operator or roll back its incomplete work.
use super::super::interface::KernelExecutionServicePort as _;
use super::GraphReads;
use super::KernelExecutionService;
use super::Keyed;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort as _;
use crate::kernels::concepts::execute::interface::ExecuteSessionServicePort as _;
use crate::kernels::concepts::execute::schema::{
    AntiPhase, KernelDispatch, KernelProgress, KernelState, PairPartner, PrimaryCount, PullRequest,
};
use crate::kernels::concepts::execute_binding::interface::ExecuteBindingServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort as _;
use crate::kernels::concepts::kernel_projection::interface::KernelProjectionServicePort as _;
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::kernels::concepts::partner_probe::interface::PartnerProbeServicePort as _;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort as _;
use crate::kernels::concepts::seeded_projection_binding::interface::SeededProjectionBindingServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort as _;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::output_binding::interface::BaseOutput;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run_driver::interface::RunDriverServicePort;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::keyed::interface::{KeyedProbeServicePort as _, KeyedServicePort};
use crate::kernels::concepts::keyed::schema::{
    Form, PairProbePhase, PendingPairFrame, ProbePlan, ProbeTarget, RestrictedTarget, SelectProbe,
};
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::ordered_sets_binding::interface::{
    OrderedSetsBindingServicePort, OrderedUnionServicePort as _,
};
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort as _;
use crate::kernels::concepts::seeded_projection::interface::SeededProjectionServicePort as _;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_access::schema::{SeedCandidate, SeededTarget};
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::schema::Destinations;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::collections::operators::union::types::UnionSource;

use crate::operator_catalog::concepts::select_execution::schema::SeedJoin;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{AntijoinArguments, SelectArguments};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, Producer};
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::native_keyed::schema::BucketedScan;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort as _;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::{NodeRows, NodeTable, RunPhase};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

impl<'scope, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
    KernelDispatchServicePort<'r, Store, I>
    for KernelExecutionService<
        &'scope I,
        &'scope O,
        &'scope Eval,
        &'scope Resolver,
        &'scope Native,
        &'scope Order,
        &'scope mut Evaluation<'r, D, Store, P, R>,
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
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        let condition = &select.condition;
        let partner = self.order.choose_pair_partner(
            self.run.program,
            node,
            &self.run.buffers.scratch.fills,
            condition.into(),
            &args.probe,
        );
        let kept_ord = self.order.kept_ordinal(partner);
        if self.run.primary_reader.is_none() {
            let primary_slot = &self.run.frame_slots[0];
            match Native::Probe::from((self.native, &mut *self.run)).select_bucket(
                kept_ord,
                condition.into(),
                primary_slot,
            )? {
                BucketedScan::Matched(bucketed) => {
                    self.run.primary_reader = Some(bucketed.reader);
                    state.primary_counted = PrimaryCount::Counted;
                    state.primary_bucket = Some(bucketed.column);
                }
                BucketedScan::Empty => {
                    self.run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                BucketedScan::Declined => {}
            }
        }
        if let Some(done) = self.ensure_nonempty_primary(owner, kept_ord, state)? {
            return Ok(done);
        }
        let kept = self.take_primary()?;
        let (matched, partner_bucket) =
            match self.resolve_pair_partner(node, select, partner, &kept, state)? {
                PairPartner::Ready { reader, bucket } => (reader, bucket),
                PairPartner::Suspend(KernelProgress::NeedNode(id)) => {
                    self.run.primary_reader = Some(kept);
                    return Ok(KernelProgress::NeedNode(id));
                }
                PairPartner::Suspend(other) => return Ok(other),
            };
        if usize::from(matched.rows()) == 0 {
            self.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let sources = self.order.order_pair_readers(partner, kept, matched);
        let bucketed = self
            .order
            .order_pair_readers(partner, state.primary_bucket, partner_bucket);
        let reaches = if matches!(self.run.inputs.phase(), RunPhase::AfterLastFile(_)) {
            let source_tables = self.order.order_pair_readers(
                partner,
                self.run.frame_slots[0].get(),
                self.run.frame_slots[1].get(),
            );
            self.select_candidate_reaches(&select.candidates, &source_tables)
        } else {
            [KeyReach::EveryPiece; 2]
        };
        self.finish_select_readers(select, args, &sources, bucketed, reaches)
    }

    /// Advance `Call::Select` (seeded closure, paired probe, or general multi-source).
    fn step_select(
        &mut self,
        node: &'r BoundNode,
        step: &PreparedStep,
        args: &SelectArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        let BoundOperation::Select(select) = &step.as_ref().data else {
            return Err(OperatorFault::Unbound);
        };
        let candidate = SeedCandidate(self.run.program, node, SeedJoin(step, args));
        let frame = &*self.run.buffers;
        if let Some(target) = Option::<SeededTarget<'_>>::from(candidate)
            && !frame.scratch.protected.contains(&target.closure_id)
            && matches!(NodeRows::from((frame, target.closure_id)), NodeRows::Absent)
        {
            if let Some(done) = self.ensure_nonempty_primary(owner, 0.into(), state)? {
                return Ok(done);
            }
            if let Some(id) = self.missing_node(target.closure_id, 0.into())? {
                return Ok(KernelProgress::NeedNode(id));
            }
            let driving = self.take_primary()?;
            let e_slot = OnceCell::new();
            let edges = self.pull_ready(target.closure_id, 0.into(), &e_slot)?;
            let graph = self.owner.policies().scans().single_source().graph_reads();
            let destination = <GraphReads<O> as GraphIndexBindingServicePort>::Index::from((
                graph,
                &edges,
                &mut self.run.buffers.scratch.graph,
            ))
            .index_graph(
                target.endpoints,
                &[],
                target.edge_shape,
                Destinations::Reachable,
            )?;
            let buffers = &mut *self.run.buffers;
            let out = <O::Writers as WritersServicePort>::Session::from((
                self.owner.policies().writers(),
                FrameLoan(&mut *buffers),
            ))
            .writer(owner, driving.rows())?;
            let table = <<O::Policies as StepPoliciesServicePort>::Seeded as SeededProjectionBindingServicePort>::Session::from((self.owner.policies().seeded(), &driving,
                graph,
                &destination,
                &mut buffers.scratch.graph,
                &mut buffers.store,
                out))
            .project_seed(&target.projection)?;
            self.run.output = self.run.buffers.store.publish_output(Some(table));
            return Ok(KernelProgress::Done);
        }
        if node.source_shapes.len() == 2 {
            return self.step_select_pair(node, select, args, state);
        }
        if node.source_shapes.len() == 1 {
            let slot = OnceCell::new();
            let (source, bucket_col) = match Native::Probe::from((self.native, &mut *self.run))
                .select_bucket(0.into(), (&select.condition).into(), &slot)?
            {
                BucketedScan::Matched(bucketed) => (bucketed.reader, Some(bucketed.column)),
                BucketedScan::Empty => {
                    self.run.output = NodeTable::Empty;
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
                self.run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            let reaches = if matches!(self.run.inputs.phase(), RunPhase::AfterLastFile(_)) {
                self.select_candidate_reaches(&select.candidates, &[slot.get(), None])
            } else {
                [KeyReach::EveryPiece; 2]
            };
            return self.finish_select_readers(
                select,
                args,
                &[source],
                [bucket_col, None],
                reaches,
            );
        }
        let count = node.source_shapes.len();
        if let Some(id) = self.first_missing_node(owner, (0..count).map(SourceOrdinal::from))? {
            return Ok(KernelProgress::NeedNode(id));
        }
        let handles = std::iter::repeat_with(OnceCell::new)
            .take(count)
            .collect::<Vec<_>>();
        let sources = self.pull_all(owner, &handles)?;
        self.finish_select_readers(
            select,
            args,
            &sources,
            [None, None],
            [KeyReach::EveryPiece; 2],
        )
    }

    /// Execute one probe step of `step_antijoin`, returning `Some(NeedNode)` if suspended.
    fn probe_one_anti(
        &mut self,
        cur_owner: PlanNodeId,
        cur_args: &'r AntijoinArguments,
        left_table: &Store::Table,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        let active = state
            .anti_stack
            .last()
            .map_or(left_table, |frame| &frame.left);
        let ProbePlan::Keyed(ProbeTarget {
            id,
            node,
            form,
            column,
            keys,
        }) = <Keyed<O> as KeyedServicePort>::Probe::from((
            self.owner.policies().scans().keyed(),
            &*self.run.buffers,
            self.owner.policies().scans().partitions(),
        ))
        .probe_target(
            self.run.program,
            &self.run.inputs.phase(),
            cur_owner,
            cur_args,
            active,
        )?
        else {
            state.anti_phase = Some(AntiPhase::Unwind { current: None });
            return Ok(None);
        };
        let next_phase = match form {
            Form::Union(mapping) => {
                if let Some(missing) = self.first_missing_node(id, [0.into(), 1.into()])? {
                    return Ok(Some(missing));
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
                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.owner.policies().restricted(), self.owner, self.run.buffers, &[lhs, rhs]))
                        .apply_union_probe(rt, mapping)?
            }
            Form::Select(selection_key) => {
                let count = node.producers.len();
                if let Some(missing) =
                    self.first_missing_node(id, (0..count).map(SourceOrdinal::from))?
                {
                    return Ok(Some(missing));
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
                let ans = self.finish_restricted_select(probe, &readers, &handles)?;
                if ans.is_some() {
                    self.count_run(id);
                }
                AntiPhase::Unwind { current: ans }
            }
            Form::Anti(inner_args) => {
                if let Some(missing) = self.missing_node(id, 0.into())? {
                    return Ok(Some(missing));
                }
                let whole_slot = OnceCell::new();
                let whole = self.pull_ready(id, 0.into(), &whole_slot)?;
                let rt = RestrictedTarget {
                    id,
                    node,
                    column,
                    keys,
                };
                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.owner.policies().restricted(), self.owner, self.run.buffers, &[whole]))
                        .apply_anti_probe(rt, inner_args, &mut state.anti_stack)?
            }
        };
        state.anti_phase = Some(next_phase);
        Ok(None)
    }

    /// Advance `Call::Antijoin` including iterative keyed right-producer probing and unwind.
    fn step_antijoin(
        &mut self,
        node: &BoundNode,
        args: &'r AntijoinArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        if let Some(done) = self.ensure_nonempty_primary(owner, 0.into(), state)? {
            return Ok(done);
        }
        if state.probe_span.is_none() {
            state.probe_span = Some(self.kit.enter(crate::kernels::constants::ANTI_PROBE.into()));
            state.anti_phase = Some(AntiPhase::Probe { owner, args });
        }
        let Some(left_table) = self.run.frame_slots[0].get() else {
            return Err(OperatorFault::NotRun);
        };
        loop {
            match state.anti_phase.take() {
                Some(AntiPhase::Probe {
                    owner: cur_owner,
                    args: cur_args,
                }) => {
                    if let Some(id) = self.probe_one_anti(cur_owner, cur_args, left_table, state)? {
                        state.anti_phase = Some(AntiPhase::Probe {
                            owner: cur_owner,
                            args: cur_args,
                        });
                        return Ok(KernelProgress::NeedNode(id));
                    }
                }
                Some(AntiPhase::Unwind { mut current }) => {
                    if let Some(frame_id) = state.anti_stack.last().map(|frame| frame.id) {
                        if current.is_none()
                            && let Some(id) = self.missing_node(frame_id, 1.into())?
                        {
                            state.anti_phase = Some(AntiPhase::Unwind { current });
                            return Ok(KernelProgress::NeedNode(id));
                        }
                        let slot = OnceCell::new();
                        let fallback = if current.is_none() {
                            Some(self.pull_ready(frame_id, 1.into(), &slot)?)
                        } else {
                            None
                        };
                        let Some(frame) = state.anti_stack.pop() else {
                            return Err(OperatorFault::NotRun);
                        };
                        let result = if let Some(right) = current {
                            let next = {
                                let reader = self.run.buffers.store.read(&right);
                                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.owner.policies().restricted(), self.owner, self.run.buffers, &[reader]))
                                    .unwind_anti_frame(frame)
                            };
                            self.run.buffers.store.release(right);
                            next
                        } else {
                            <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.owner.policies().restricted(), self.owner,
                                self.run.buffers,
                                fallback.as_slice()))
                            .unwind_anti_frame(frame)
                        };
                        current = Some(result?);
                        state.anti_phase = Some(AntiPhase::Unwind { current });
                        continue;
                    }
                    if let Some(owned) = current {
                        self.leave_probe(state);
                        let left = self.take_primary()?;
                        self.ordered_sets()
                            .finish_anti_owned(node, args, &left, owned)?;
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
                    self.ordered_sets().finish_antijoin(
                        node,
                        args,
                        &left,
                        &right,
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
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        let count = node.producers.len();
        if count == 2 {
            if let Some(id) = self.ensure_primary(owner, 0.into(), state)? {
                return Ok(KernelProgress::NeedNode(id));
            }
            if let Some(id) = self.missing_node(owner, 1.into())? {
                return Ok(KernelProgress::NeedNode(id));
            }
            let left = self.take_primary()?;
            let right = self.pull_ready(owner, 1.into(), &self.run.frame_slots[1])?;
            let mut non_empty = Vec::with_capacity(2);
            if usize::from(left.rows()) > 0 {
                non_empty.push(UnionSource {
                    input: 0.into(),
                    reader: left,
                });
            }
            if usize::from(right.rows()) > 0 {
                non_empty.push(UnionSource {
                    input: 1.into(),
                    reader: right,
                });
            }
            if non_empty.is_empty() {
                self.run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            O::UnionSession::from((
                self.owner.set_policy(),
                (&mut *self.run, non_empty.as_slice()),
            ))
            .union_many(node, step)?;
            return Ok(KernelProgress::Done);
        }
        for ord in state.union_next..count {
            if let Some(id) = self.missing_node(owner, ord.into())? {
                state.union_next = ord;
                return Ok(KernelProgress::NeedNode(id));
            }
        }
        state.union_next = count;
        let mut active_ords = Vec::new();
        for ord in 0..count {
            if let Some(Producer::Node(id)) = node.producers.get(ord)
                && matches!(
                    <&NodeTable<_>>::from((&self.run.buffers.scratch, *id)),
                    NodeTable::Empty
                )
            {
                continue;
            }
            active_ords.push(ord);
        }
        if active_ords.is_empty() {
            self.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let handles = std::iter::repeat_with(OnceCell::new)
            .take(active_ords.len())
            .collect::<Vec<_>>();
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
            self.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        O::UnionSession::from((
            self.owner.set_policy(),
            (&mut *self.run, non_empty.as_slice()),
        ))
        .union_many(node, step)?;
        Ok(KernelProgress::Done)
    }

    /// Advance one non-recursive step of kernel execution, returning `NeedNode` when an upstream run is needed.
    fn step_kernel(
        &mut self,
        node: &'r BoundNode,
        step: &PreparedStep,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        match KernelDispatch::try_from(&node.call)? {
            KernelDispatch::Base => {
                if let Some(id) = self.missing_node(owner, 0.into())? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let mark = self.run.buffers.scratch.temporaries.len().into();
                let slot = OnceCell::new();
                let rows = self.pull_ready(owner, 0.into(), &slot)?.rows();
                self.run.output = <O::Base as BaseOutput<_>>::Writer::from((
                    self.owner.output_policy(),
                    FrameLoan(&mut *self.run.buffers),
                ))
                .finish_base(slot, rows, mark)?
                .0;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Paired => {
                let fills = &self.run.buffers.scratch.fills;
                let first = self
                    .order
                    .choose_paired_first(self.run.program, node, fills);
                let second = self.order.kept_ordinal(first);
                if let Some(done) = self.ensure_nonempty_primary(owner, first, state)? {
                    return Ok(done);
                }
                if let Some(id) = self.missing_node(owner, second)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let first_reader = self.take_primary()?;
                let second_reader = self.pull_ready(owner, second, &self.run.frame_slots[1])?;
                if usize::from(second_reader.rows()) == 0 {
                    self.run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                let [left, right] =
                    self.order
                        .order_pair_readers(second, first_reader, second_reader);
                self.ordered_sets().run_paired(node, &left, &right)?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Select(args) => self.step_select(node, step, args, state),
            KernelDispatch::Antijoin(args) => self.step_antijoin(node, args, state),
            KernelDispatch::RenderSyntax(args) => {
                if let Some(id) = self.ensure_primary(owner, 0.into(), state)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let source = self.take_primary()?;
                let start = self.kit.enter(crate::kernels::constants::RENDER.into());
                let answer = self
                    .standard(Some(&source), [None; 3])
                    .run_render(node, args);
                self.kit.leave(start, &[]);
                answer?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Union => self.step_union(node, step, state),
            KernelDispatch::Standard(primary_ordinal) => {
                if let Some(prim) = primary_ordinal
                    && let Some(id) = self.ensure_primary(owner, prim, state)?
                {
                    return Ok(KernelProgress::NeedNode(id));
                }
                if let Some(id) = self.missing_standard_node(node, &mut state.axis_plan)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let axis_plan = super::standard_axis_plan(node, state.axis_plan)?;
                let primary = Option::take(&mut self.run.primary_reader);
                let slots = [const { OnceCell::new() }; 3];
                let mut extras: [Option<Store::Reader<'_>>; 3] = [None, None, None];
                loop {
                    let request = self
                        .standard(primary.as_ref(), extras)
                        .next_pull(axis_plan, node)?;
                    let ordinal = match request {
                        PullRequest::Ready => break,
                        PullRequest::Primary(_) => return Err(OperatorFault::MissingInput),
                        PullRequest::Standard(ordinal) => ordinal,
                    };
                    if let Some(id) = self.missing_node(owner, ordinal)? {
                        self.run.primary_reader = primary;
                        return Ok(KernelProgress::NeedNode(id));
                    }
                    let (slot, extra) = slots
                        .iter()
                        .zip(&mut extras)
                        .find(|(_, reader)| reader.is_none())
                        .ok_or(OperatorFault::MissingInput)?;
                    *extra = Some(self.pull_ready(owner, ordinal, slot)?);
                }
                self.standard(primary.as_ref(), extras)
                    .run_standard(axis_plan, node, step)?;
                Ok(KernelProgress::Done)
            }
        }
    }

    /// Release pending antijoin resources and close any open probe span on error.
    fn abort_kernel(&mut self, mut state: KernelState<'_, Store, I::Start>)
    where
        Store: Tables,
    {
        if let Some(AntiPhase::Unwind {
            current: Some(owned),
        }) = state.anti_phase.take()
        {
            self.run.buffers.store.release(owned);
        }
        for frame in state.anti_stack.drain(..) {
            self.run.buffers.store.release(frame.left);
        }
        if let Some(mut probe) = state.pair_probe.take() {
            match probe.phase.take() {
                Some(PairProbePhase::Unwind {
                    current: Some(owned),
                }) => {
                    self.run.buffers.store.release(owned);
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
                    } => self.run.buffers.store.release(filtered_source),
                    PendingPairFrame::Anti { filtered_left, .. } => {
                        self.run.buffers.store.release(filtered_left);
                    }
                }
            }
        }
        self.leave_probe(&mut state);
    }
}
