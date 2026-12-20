//! Advance the active operator or roll back its incomplete work.
use super::GraphReads;
use super::Keyed;
use super::{ExecutionRun, KernelExecutionService};
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort as _;
use crate::kernels::concepts::execute::interface::{
    ExecuteServicePort, ExecuteSessionServicePort as _,
};
use crate::kernels::concepts::execute::schema::{
    AntiPhase, AntiProbeState, KernelDispatch, KernelMode, KernelProgress, KernelState,
    PairPartner, PairProbeOutcome, PairProbeSlot, PairProbeState, PrimaryBucket, PrimaryCount,
    ProbeSpan, PullRequest, RestrictedSelectFrame, SelectPairState,
};
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort as _;
use crate::kernels::concepts::kernel_projection::interface::{
    KernelProjectionServicePort, KernelProjectionSessionServicePort as _,
};
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::kernels::concepts::partner_descent::interface::PartnerDescentServicePort as _;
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
use crate::run::concepts::inputs::schema::StorageTable;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run_driver::interface::RunDriverServicePort;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::keyed::interface::{KeyedProbeServicePort as _, KeyedServicePort};
use crate::kernels::concepts::keyed::schema::{
    Form, PairProbePhase, PendingPairFrame, ProbeEligibility, ProbePlan, ProbeTarget,
    RestrictedTarget, SelectProbe, SelectedKey,
};
use crate::kernels::concepts::ordered_sets_binding::interface::{
    OrderedAlignedSetsServicePort as _, OrderedAntiOwnedServicePort as _,
    OrderedPairSetsServicePort as _, OrderedSetsBindingServicePort, OrderedUnionServicePort as _,
};
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort as _;
use crate::kernels::concepts::seeded_projection::interface::SeededProjectionServicePort as _;
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort as _;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_access::schema::{SeedCandidate, SeededTarget};
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::schema::Destinations;
use crate::kernels::types::{Evaluation, SelectScratch};
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::collections::operators::union::types::UnionSource;

use crate::operator_catalog::concepts::select_execution::schema::SeedJoin;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{AntijoinArguments, SelectArguments};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, FaultRisk, Producer};
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::native_keyed::schema::{BucketedScan, KeyProbeResult, NativePartner};
use crate::run::concepts::native_probe::interface::NativeProbeServicePort as _;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::recipe_session::schema::RecipeLookup;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::{NodeRows, NodeTable, RunPhase, WriterSlot};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Return the mutable antijoin probe state, initializing an unspanned unwind holder if idle.
fn ensure_anti_state<'m, 'a, S, Span>(
    mode: &'m mut KernelMode<'a, S, Span>,
) -> Result<&'m mut AntiProbeState<'a, S, Span>, OperatorFault>
where
    S: Tables,
{
    if !matches!(mode, KernelMode::Antijoin(_)) {
        *mode = KernelMode::Antijoin(AntiProbeState {
            span: ProbeSpan::Closed,
            phase: AntiPhase::Unwind { current: None },
            stack: Vec::new(),
        });
    }
    match mode {
        KernelMode::Antijoin(anti) => Ok(anti),
        KernelMode::Idle
        | KernelMode::Axis(_)
        | KernelMode::SelectPair(_)
        | KernelMode::Union { .. } => Err(OperatorFault::NotRun),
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
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.0.run.node;
        if let Some(prim) = primary_ordinal
            && let Some(id) = self.ensure_primary(owner, prim, state)?
        {
            return Ok(KernelProgress::NeedNode(id));
        }
        if let Some(id) = self.missing_standard_node(node, &mut state.mode)? {
            return Ok(KernelProgress::NeedNode(id));
        }
        let axis_plan = super::standard_axis_plan(node, &state.mode)?;
        let primary = Option::take(&mut self.0.run.primary_reader);
        let slots = [const { OnceCell::new() }; 3];
        let mut extras: [Option<Store::Reader<'_>>; 3] = [None, None, None];
        let policies = self.0.owner.policies();
        loop {
            let request =
                <<O::Policies as StepPoliciesServicePort>::Standard as ExecuteServicePort>::Session::from(
                    (
                        policies.standard_dispatch().step_policy(),
                        policies,
                        &mut *self.0.run,
                        primary.as_ref(),
                        extras,
                    ),
                )
                .next_pull(axis_plan, node)?;
            let ordinal = match request {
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
        <<O::Policies as StepPoliciesServicePort>::Standard as ExecuteServicePort>::Session::from(
            (
                policies.standard_dispatch().step_policy(),
                policies,
                &mut *self.0.run,
                primary.as_ref(),
                extras,
            ),
        )
        .run_standard(axis_plan, node, step)?;
        Ok(KernelProgress::Done)
    }

    /// Unwind one pending outer antijoin frame, returning `NeedNode` if a fallback input is missing.
    fn unwind_pending_anti_frame(
        &mut self,
        frame_id: PlanNodeId,
        current: Option<Store::Table>,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        if current.is_none()
            && let Some(id) = self.missing_node(frame_id, 1.into())?
        {
            return Ok(Some(id));
        }
        let slot = OnceCell::new();
        let fallback = if current.is_none() {
            Some(self.pull_ready(frame_id, 1.into(), &slot)?)
        } else {
            None
        };
        let KernelMode::Antijoin(anti) = &mut state.mode else {
            return Err(OperatorFault::NotRun);
        };
        let Some(frame) = anti.stack.pop() else {
            return Err(OperatorFault::NotRun);
        };
        let result = if let Some(right) = current {
            let next = {
                let reader = self.0.run.buffers.store.read(&right);
                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.0.owner.policies().restricted(), self.0.owner, self.0.run.buffers, &[reader]))
                    .unwind_anti_frame(frame)
            };
            self.0.run.buffers.store.release(right);
            next
        } else {
            <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.0.owner.policies().restricted(), self.0.owner,
                self.0.run.buffers,
                fallback.as_slice()))
            .unwind_anti_frame(frame)
        };
        let next = Some(result?);
        if let KernelMode::Antijoin(updated) = &mut state.mode {
            updated.phase = AntiPhase::Unwind { current: next };
        }
        Ok(None)
    }

    /// Choose and latch the two-source `Select` partner ordinal across `NeedNode` suspensions.
    fn pair_partner(
        &self,
        node: &'r BoundNode,
        select: &Selection,
        args: &SelectArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> SourceOrdinal {
        if let KernelMode::SelectPair(pair) = &state.mode {
            return pair.partner;
        }
        let mut chosen = self.0.order.choose_pair_partner(
            self.0.run.program,
            node,
            &self.0.run.buffers.scratch.fills,
            select.into(),
            &args.probe,
        );
        if self.0.run.primary_reader.is_none()
            && node.profile.subgraph_may_fault == FaultRisk::Clean
        {
            let kept_cand = self.0.order.kept_ordinal(chosen);
            let kept_absent = matches!(
                node.producers.get(usize::from(kept_cand)),
                Some(Producer::Node(id))
                    if matches!(NodeRows::from((&*self.0.run.buffers, *id)), NodeRows::Absent)
            );
            let partner_tiny_ready = matches!(
                node.producers.get(usize::from(chosen)),
                Some(Producer::Node(id))
                    if matches!(
                        NodeRows::from((&*self.0.run.buffers, *id)),
                        NodeRows::Materialized(reader) if usize::from(reader.rows()) <= 32
                    )
            );
            if kept_absent && partner_tiny_ready {
                chosen = kept_cand;
            }
        }
        state.mode = KernelMode::SelectPair(SelectPairState {
            partner: chosen,
            primary_bucket: PrimaryBucket::Unbucketed,
            probe: PairProbeSlot::Idle,
        });
        chosen
    }

    /// Resolve `other_ord` of a restricted two-source `Select` directly via native tree probing.
    pub(super) fn try_native_pair_partner(
        &mut self,
        id: PlanNodeId,
        node: &'r BoundNode,
        other_ord: SourceOrdinal,
        filtered_source: &Store::Table,
    ) -> Result<NativePartner<Store::Table>, OperatorFault> {
        let step = {
            let mut recipes = <Eval::Recipes as WorkerRecipeServicePort>::Session::from((
                self.0.evaluator.recipes(),
                FrameLoan(&mut *self.0.run.buffers),
            ));
            if let RecipeLookup::Hit(found) = recipes.cached_recipe(id, node) {
                found
            } else {
                let shapes = node.source_shapes.iter().collect::<Vec<_>>();
                let built = self.0.owner.prepare(
                    self.0.run.program,
                    id,
                    &shapes,
                    self.0.run.inputs.kind_words(),
                    self.0.run.resources.symbols(),
                )?;
                recipes.store_recipe(id, node, built)?
            }
        };
        let BoundOperation::Select(selection) = &step.as_ref().0.data else {
            return Ok(NativePartner::Declined);
        };
        let ProbePlan::Keyed(eq_cols) = <Keyed<O> as KeyedServicePort>::Probe::from((
            self.0.owner.policies().scans().keyed(),
            &*self.0.run.buffers,
            self.0.owner.policies().scans().partitions(),
        ))
        .pair_equijoin_columns(&selection.candidates, other_ord, &node.source_shapes) else {
            return Ok(NativePartner::Declined);
        };
        let keys = self
            .0
            .run
            .buffers
            .store
            .each_key(filtered_source, eq_cols.kept);
        match Native::Probe::from((self.0.native, &mut *self.0.run)).project_keys(
            id,
            other_ord,
            eq_cols.partner,
            keys,
        )? {
            KeyProbeResult::Matched(table) => Ok(NativePartner::Matched(table)),
            KeyProbeResult::Empty => Ok(NativePartner::Empty),
            KeyProbeResult::Declined(_) => Ok(NativePartner::Declined),
        }
    }

    /// Decide whether a restricted two-source `Select` should descend into `other_ord`.
    pub(super) fn next_select_descent_phase(
        &self,
        target_node: &'r BoundNode,
        other_ord: SourceOrdinal,
        filtered_source: &Store::Table,
        filtered_rows: ryo_table::table::types::RowCount,
    ) -> Result<PairProbePhase<'r, Store>, OperatorFault> {
        if let (Some(step), Some(Producer::Node(other_id))) = (
            target_node.binding.as_ref(),
            target_node.producers.get(usize::from(other_ord)),
        ) && let BoundOperation::Select(inner_sel) = &step.as_ref().0.data
            && let ProbePlan::Keyed(eq_cols) = <Keyed<O> as KeyedServicePort>::Probe::from((
                self.0.owner.policies().scans().keyed(),
                &*self.0.run.buffers,
                self.0.owner.policies().scans().partitions(),
            ))
            .pair_equijoin_columns(
                &inner_sel.candidates,
                other_ord,
                &target_node.source_shapes,
            )
            && <Keyed<O> as KeyedServicePort>::Probe::from((
                self.0.owner.policies().scans().keyed(),
                &*self.0.run.buffers,
                self.0.owner.policies().scans().partitions(),
            ))
            .pair_probe_eligibility(
                self.0.run.program,
                &self.0.run.inputs.phase(),
                *other_id,
                eq_cols.partner,
                filtered_rows,
            )? == ProbeEligibility::Eligible
        {
            let store = &self.0.run.buffers.store;
            Ok(PairProbePhase::Descend {
                target_id: *other_id,
                target_col: eq_cols.partner,
                keys: store.each_key(filtered_source, eq_cols.kept),
                policy: crate::operands::types::NullKeyPolicy::SkipNull,
            })
        } else {
            Ok(PairProbePhase::Unwind { current: None })
        }
    }

    /// Execute one restricted single-source `Select` over `filtered_source` and release it.
    pub(super) fn unwind_pair_select_unary(
        &mut self,
        id: PlanNodeId,
        node: &'r BoundNode,
        args: &'r SelectArguments,
        filtered_source: Store::Table,
    ) -> Result<Store::Table, OperatorFault> {
        let step_result = {
            let mut recipes = <Eval::Recipes as WorkerRecipeServicePort>::Session::from((
                self.0.evaluator.recipes(),
                FrameLoan(&mut *self.0.run.buffers),
            ));
            if let RecipeLookup::Hit(found) = recipes.cached_recipe(id, node) {
                Ok(found)
            } else {
                let shapes = node.source_shapes.iter().collect::<Vec<_>>();
                self.0
                    .owner
                    .prepare(
                        self.0.run.program,
                        id,
                        &shapes,
                        self.0.run.inputs.kind_words(),
                        self.0.run.resources.symbols(),
                    )
                    .and_then(|built| recipes.store_recipe(id, node, built))
            }
        };
        let result = step_result.and_then(|step| {
            let BoundOperation::Select(selection) = &step.as_ref().0.data else {
                return Err(OperatorFault::WrongOperation);
            };
            let phase =
                if node.profile.file_domain == crate::operands::types::FileDomain::SingleFileClean
                {
                    PairPhase::SingleFileClean
                } else {
                    PairPhase::SingleFile
                };
            let spec = SelectSpec {
                select: selection,
                args,
                bucketed: [None, None],
                phase,
                reaches: [KeyReach::EveryPiece; 2],
            };
            let writers = self.0.owner.policies().writers();
            let slot = <O::Writers as WritersServicePort>::Session::from((
                writers,
                FrameLoan(&mut *self.0.run.buffers),
            ))
            .ensure_output_slot(WriterSlot::Output(id), &node.shape);
            let st = &mut self.0.run.buffers.scratch;
            let Some(prepared) = st.prepared_shapes.get(slot.0) else {
                return Err(OperatorFault::NotRun);
            };
            let filtered_read = self.0.run.buffers.store.read(&filtered_source);
            let mut out = <O::Writers as WritersServicePort>::Writer::from((
                writers,
                &mut self.0.run.buffers.store,
                prepared,
                0.into(),
            ));
            let scratch = SelectScratch {
                seen: &mut st.projected,
                answers: &mut st.answers,
            };
            let policy = self.0.owner.selection();
            let paths = <<O::Policies as StepPoliciesServicePort>::Paths as SelectionPathsBindingServicePort>::Session::from((
                self.0.owner.policies().paths(),
                self.0.owner,
                policy,
                std::slice::from_ref(&filtered_read),
                self.0.run.resources,
                &mut out,
                scratch,
            ));
            let outcome = <O::Binding as SelectionBindingServicePort>::Scan::from((policy, paths))
                .select_rows(spec);
            out.finish_lazy_table(outcome)
        });
        self.0.run.buffers.store.release(filtered_source);
        let table = result?;
        self.count_run(id);
        Ok(table)
    }

    /// Build an empty `AntiPhase::Unwind` result for `id` after counting a zero-row probe.
    fn empty_anti_phase(
        &mut self,
        id: PlanNodeId,
        node: &'r BoundNode,
    ) -> Result<AntiPhase<'r, Store>, OperatorFault> {
        self.count_run(id);
        let empty = <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.0.owner.policies().restricted(), self.0.owner, self.0.run.buffers, &[]))
            .empty_table_of(id, &node.shape)?;
        Ok(AntiPhase::Unwind {
            current: Some(empty),
        })
    }

    /// Probe a `Form::Select` right producer of an `Antijoin`, preferring direct native tree key
    /// probing before falling back to pulling and gathering its materialized sources.
    fn probe_anti_select(
        &mut self,
        id: PlanNodeId,
        node: &'r BoundNode,
        selection_key: SelectedKey<'r>,
        keys: Store::DistinctKeys,
    ) -> Result<Result<AntiPhase<'r, Store>, PlanNodeId>, OperatorFault> {
        let count = node.producers.len();
        let keyed_ord = selection_key.term.source;
        let native = if count == 1 || count == 2 {
            Native::Probe::from((self.0.native, &mut *self.0.run)).project_keys(
                id,
                keyed_ord,
                selection_key.term.column,
                keys,
            )?
        } else {
            KeyProbeResult::Declined(keys)
        };
        match native {
            KeyProbeResult::Empty => Ok(Ok(self.empty_anti_phase(id, node)?)),
            KeyProbeResult::Matched(filtered_source) => {
                if count == 1 {
                    let table = self.unwind_pair_select_unary(
                        id,
                        node,
                        selection_key.arguments,
                        filtered_source,
                    )?;
                    return Ok(Ok(AntiPhase::Unwind {
                        current: Some(table),
                    }));
                }
                let other_ord = self.0.order.kept_ordinal(keyed_ord);
                let frame = RestrictedSelectFrame {
                    id,
                    node,
                    args: selection_key.arguments,
                    other_source: other_ord,
                };
                match self.try_native_pair_partner(id, node, other_ord, &filtered_source)? {
                    NativePartner::Matched(other_table) => {
                        let table =
                            self.unwind_pair_select(frame, filtered_source, Some(other_table))?;
                        Ok(Ok(AntiPhase::Unwind {
                            current: Some(table),
                        }))
                    }
                    NativePartner::Empty => {
                        self.0.run.buffers.store.release(filtered_source);
                        Ok(Ok(self.empty_anti_phase(id, node)?))
                    }
                    NativePartner::Declined => {
                        if let Some(missing) = self.missing_node(id, other_ord)? {
                            self.0.run.buffers.store.release(filtered_source);
                            return Ok(Err(missing));
                        }
                        let table = self.unwind_pair_select(frame, filtered_source, None)?;
                        Ok(Ok(AntiPhase::Unwind {
                            current: Some(table),
                        }))
                    }
                }
            }
            KeyProbeResult::Declined(fallback_keys) => {
                if let Some(missing) =
                    self.first_missing_node(id, (0..count).map(SourceOrdinal::from))?
                {
                    return Ok(Err(missing));
                }
                let handles = std::iter::repeat_with(OnceCell::new)
                    .take(count)
                    .collect::<Vec<_>>();
                let readers = self.pull_all(id, &handles)?;
                let probe = SelectProbe {
                    id,
                    node,
                    selection_key,
                    keys: fallback_keys,
                };
                let ans = <Self as KernelProjectionServicePort<Store>>::Session::from((
                    self.projection_policy(),
                    readers.as_slice(),
                ))
                .finish_restricted_select(probe, &handles)?;
                if ans.is_some() {
                    self.count_run(id);
                }
                Ok(Ok(AntiPhase::Unwind { current: ans }))
            }
        }
    }

    /// Resolve the companion input and unwind the top `PendingPairFrame::Select` frame.
    pub(super) fn unwind_select_pair_frame(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        current: Option<Store::Table>,
        missing_id: PlanNodeId,
        missing_node: &'r BoundNode,
        missing_ord: SourceOrdinal,
    ) -> Result<Option<PairProbeOutcome<Store::Table>>, OperatorFault> {
        let mut resolved_other = current;
        if resolved_other.is_none() {
            let native_partner = {
                let Some(PendingPairFrame::Select {
                    filtered_source, ..
                }) = probe.stack.last()
                else {
                    return Err(OperatorFault::NotRun);
                };
                self.try_native_pair_partner(
                    missing_id,
                    missing_node,
                    missing_ord,
                    filtered_source,
                )?
            };
            match native_partner {
                NativePartner::Matched(table) => {
                    resolved_other = Some(table);
                }
                NativePartner::Empty => {
                    let Some(PendingPairFrame::Select {
                        id,
                        node,
                        filtered_source,
                        ..
                    }) = probe.stack.pop()
                    else {
                        return Err(OperatorFault::NotRun);
                    };
                    self.0.run.buffers.store.release(filtered_source);
                    self.count_run(id);
                    let empty = <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.0.owner.policies().restricted(), self.0.owner, self.0.run.buffers, &[]))
                        .empty_table_of(id, &node.shape)?;
                    probe.phase = Some(PairProbePhase::Unwind {
                        current: Some(empty),
                    });
                    return Ok(None);
                }
                NativePartner::Declined => {
                    if let Some(missing) = self.missing_node(missing_id, missing_ord)? {
                        probe.phase = Some(PairProbePhase::Unwind {
                            current: resolved_other,
                        });
                        return Ok(Some(PairProbeOutcome::NeedNode(missing)));
                    }
                }
            }
        }
        let Some(PendingPairFrame::Select {
            id,
            node,
            args,
            other_source,
            filtered_source,
        }) = probe.stack.pop()
        else {
            return Err(OperatorFault::NotRun);
        };
        let frame = RestrictedSelectFrame {
            id,
            node,
            args,
            other_source,
        };
        let table = self.unwind_pair_select(frame, filtered_source, resolved_other)?;
        probe.phase = Some(PairProbePhase::Unwind {
            current: Some(table),
        });
        Ok(None)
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
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.0.run.node;
        if self.0.run.primary_reader.is_none()
            && node.profile.subgraph_may_fault == FaultRisk::Clean
            && node.producers.iter().any(|producer| {
                matches!(
                    producer,
                    Producer::Node(id)
                        if matches!(NodeRows::from((&*self.0.run.buffers, *id)), NodeRows::Empty)
                )
            })
        {
            self.0.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let partner = self.pair_partner(node, select, args, state);
        let kept_ord = self.0.order.kept_ordinal(partner);
        if self.0.run.primary_reader.is_none() {
            let primary_slot = &self.0.run.frame_slots[0];
            match Native::Probe::from((self.0.native, &mut *self.0.run)).select_bucket(
                kept_ord,
                select.into(),
                primary_slot,
            )? {
                BucketedScan::Matched(bucketed) => {
                    self.0.run.primary_reader = Some(bucketed.reader);
                    state.primary_counted = PrimaryCount::Counted;
                    if let KernelMode::SelectPair(pair) = &mut state.mode {
                        pair.primary_bucket = PrimaryBucket::Bucketed(bucketed.column);
                    }
                }
                BucketedScan::Empty => {
                    self.0.run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                BucketedScan::Declined => {}
            }
        }
        if let Some(done) = self.ensure_nonempty_primary(owner, kept_ord, state)? {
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
        let sources = self.0.order.order_pair_readers(partner, kept, matched);
        let primary_bucket = match &state.mode {
            KernelMode::SelectPair(pair) => pair.primary_bucket.into(),
            KernelMode::Idle
            | KernelMode::Axis(_)
            | KernelMode::Antijoin(_)
            | KernelMode::Union { .. } => None,
        };
        let bucketed = self
            .0
            .order
            .order_pair_readers(partner, primary_bucket, partner_bucket);
        let reaches = if matches!(self.0.run.inputs.phase(), RunPhase::AfterLastFile(_)) {
            let source_tables = self.0.order.order_pair_readers(
                partner,
                self.0.run.frame_slots[0].get(),
                self.0.run.frame_slots[1].get(),
            );
            self.select_candidate_reaches(&select.candidates, &source_tables)
        } else {
            [KeyReach::EveryPiece; 2]
        };
        <Self as KernelProjectionServicePort<Store>>::Session::from((
            self.projection_policy(),
            sources.as_slice(),
        ))
        .finish_select_readers(select, args, bucketed, reaches)
    }

    /// Advance `Call::Select` (seeded closure, paired probe, or general multi-source).
    fn step_select(
        &mut self,
        node: &'r BoundNode,
        step: &PreparedStep,
        args: &SelectArguments,
        state: &mut KernelState<'r, Store, I::Start>,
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
            if let Some(done) = self.ensure_nonempty_primary(owner, 0.into(), state)? {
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
            let table = <<O::Policies as StepPoliciesServicePort>::Seeded as SeededProjectionBindingServicePort>::Session::from((
                policies.seeded(),
                &driving,
                graph,
                &destination,
                &mut buffers.scratch.graph,
                &mut buffers.store,
                out,
            ))
            .project_seed(&target.projection)?;
            self.0.run.output = self.0.run.buffers.store.publish_output(Some(table));
            return Ok(KernelProgress::Done);
        }
        if node.source_shapes.len() == 2 {
            return self.step_select_pair(node, select, args, state);
        }
        if node.source_shapes.len() == 1 {
            let slot = OnceCell::new();
            let (source, bucket_col) = match Native::Probe::from((self.0.native, &mut *self.0.run))
                .select_bucket(0.into(), select.into(), &slot)?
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
            return <Self as KernelProjectionServicePort<Store>>::Session::from((
                self.projection_policy(),
                sources.as_slice(),
            ))
            .finish_select_readers(select, args, [bucket_col, None], reaches);
        }
        let count = node.source_shapes.len();
        if let Some(id) = self.first_missing_node(owner, (0..count).map(SourceOrdinal::from))? {
            return Ok(KernelProgress::NeedNode(id));
        }
        let handles = std::iter::repeat_with(OnceCell::new)
            .take(count)
            .collect::<Vec<_>>();
        let sources = self.pull_all(owner, &handles)?;
        <Self as KernelProjectionServicePort<Store>>::Session::from((
            self.projection_policy(),
            sources.as_slice(),
        ))
        .finish_select_readers(select, args, [None, None], [KeyReach::EveryPiece; 2])
    }

    /// Execute one probe step of `step_antijoin`, returning `Some(NeedNode)` if suspended.
    fn probe_one_anti(
        &mut self,
        cur_owner: PlanNodeId,
        cur_args: &'r AntijoinArguments,
        left_table: &Store::Table,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        let active = match &state.mode {
            KernelMode::Antijoin(anti) => anti.stack.last().map_or(left_table, |frame| &frame.left),
            KernelMode::Idle
            | KernelMode::Axis(_)
            | KernelMode::SelectPair(_)
            | KernelMode::Union { .. } => left_table,
        };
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
            ensure_anti_state(&mut state.mode)?.phase = AntiPhase::Unwind { current: None };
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
                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.0.owner.policies().restricted(), self.0.owner, self.0.run.buffers, &[lhs, rhs]))
                        .apply_union_probe(rt, mapping)?
            }
            Form::Select(selection_key) => {
                match self.probe_anti_select(id, node, selection_key, keys)? {
                    Ok(phase) => phase,
                    Err(missing) => return Ok(Some(missing)),
                }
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
                let anti = ensure_anti_state(&mut state.mode)?;
                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.0.owner.policies().restricted(), self.0.owner, self.0.run.buffers, &[whole]))
                        .apply_anti_probe(rt, inner_args, &mut anti.stack)?
            }
        };
        ensure_anti_state(&mut state.mode)?.phase = next_phase;
        Ok(None)
    }

    /// Advance `Call::Antijoin` including iterative keyed right-producer probing and unwind.
    fn step_antijoin(
        &mut self,
        node: &BoundNode,
        args: &'r AntijoinArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.0.run.node;
        if let Some(done) = self.ensure_nonempty_primary(owner, 0.into(), state)? {
            return Ok(done);
        }
        if !matches!(state.mode, KernelMode::Antijoin(_)) {
            state.mode = KernelMode::Antijoin(AntiProbeState {
                span: ProbeSpan::Open(
                    self.0
                        .kit
                        .enter(crate::kernels::constants::ANTI_PROBE.into()),
                ),
                phase: AntiPhase::Probe { owner, args },
                stack: Vec::new(),
            });
        }
        let Some(left_table) = self.0.run.frame_slots[0].get() else {
            return Err(OperatorFault::NotRun);
        };
        loop {
            let probe_step = match &mut state.mode {
                KernelMode::Antijoin(anti) => match &mut anti.phase {
                    AntiPhase::Probe {
                        owner: cur_owner,
                        args: cur_args,
                    } => Ok((*cur_owner, *cur_args)),
                    AntiPhase::Unwind { current } => Err(current.take()),
                },
                KernelMode::Idle
                | KernelMode::Axis(_)
                | KernelMode::SelectPair(_)
                | KernelMode::Union { .. } => return Err(OperatorFault::NotRun),
            };
            match probe_step {
                Ok((cur_owner, cur_args)) => {
                    if let Some(id) = self.probe_one_anti(cur_owner, cur_args, left_table, state)? {
                        return Ok(KernelProgress::NeedNode(id));
                    }
                }
                Err(current) => {
                    let frame_id = match &state.mode {
                        KernelMode::Antijoin(anti) => anti.stack.last().map(|frame| frame.id),
                        KernelMode::Idle
                        | KernelMode::Axis(_)
                        | KernelMode::SelectPair(_)
                        | KernelMode::Union { .. } => None,
                    };
                    if let Some(frame_id) = frame_id {
                        if let Some(id) =
                            self.unwind_pending_anti_frame(frame_id, current, state)?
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
        let owner = self.0.run.node;
        let count = node.producers.len();
        if count == 2 {
            if let Some(id) = self.ensure_primary(owner, 0.into(), state)? {
                return Ok(KernelProgress::NeedNode(id));
            }
            if let Some(id) = self.missing_node(owner, 1.into())? {
                return Ok(KernelProgress::NeedNode(id));
            }
            let left = self.take_primary()?;
            let right = self.pull_ready(owner, 1.into(), &self.0.run.frame_slots[1])?;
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
                self.0.run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            O::UnionSession::from((
                self.0.owner.set_policy(),
                (&mut *self.0.run, non_empty.as_slice()),
            ))
            .union_many(node, step)?;
            return Ok(KernelProgress::Done);
        }
        let start = match state.mode {
            KernelMode::Union { next } => next,
            KernelMode::Idle
            | KernelMode::Axis(_)
            | KernelMode::SelectPair(_)
            | KernelMode::Antijoin(_) => 0,
        };
        for ord in start..count {
            if let Some(id) = self.missing_node(owner, ord.into())? {
                state.mode = KernelMode::Union { next: ord };
                return Ok(KernelProgress::NeedNode(id));
            }
        }
        state.mode = KernelMode::Union { next: count };
        let mut active_ords = Vec::new();
        for ord in 0..count {
            if let Some(Producer::Node(id)) = node.producers.get(ord)
                && matches!(
                    StorageTable::from((&self.0.run.buffers.scratch, *id)).0,
                    NodeTable::Empty
                )
            {
                continue;
            }
            active_ords.push(ord);
        }
        if active_ords.is_empty() {
            self.0.run.output = NodeTable::Empty;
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
            self.0.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        O::UnionSession::from((
            self.0.owner.set_policy(),
            (&mut *self.0.run, non_empty.as_slice()),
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
        let owner = self.0.run.node;
        match KernelDispatch::try_from(&node.call)? {
            KernelDispatch::Base => {
                if let Some(id) = self.missing_node(owner, 0.into())? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let mark = self.0.run.buffers.scratch.temporaries.len().into();
                let slot = OnceCell::new();
                let rows = self.pull_ready(owner, 0.into(), &slot)?.rows();
                self.0.run.output = <O::Base as BaseOutput<_>>::Writer::from((
                    self.0.owner.output_policy(),
                    FrameLoan(&mut *self.0.run.buffers),
                ))
                .finish_base(slot, rows, mark)?
                .0;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Paired => {
                let fills = &self.0.run.buffers.scratch.fills;
                let first = self
                    .0
                    .order
                    .choose_paired_first(self.0.run.program, node, fills);
                let second = self.0.order.kept_ordinal(first);
                if let Some(done) = self.ensure_nonempty_primary(owner, first, state)? {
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
                if let Some(id) = self.ensure_primary(owner, 0.into(), state)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let source = self.take_primary()?;
                let start = self.0.kit.enter(crate::kernels::constants::RENDER.into());
                let policies = self.0.owner.policies();
                let answer = <<O::Policies as StepPoliciesServicePort>::Standard as ExecuteServicePort>::Session::from((
                    policies.standard_dispatch().step_policy(),
                    policies,
                    &mut *self.0.run,
                    Some(&source),
                    [None; 3],
                ))
                .run_render(node, args);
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
    fn abort_kernel(&mut self, mut state: KernelState<'_, Store, I::Start>)
    where
        Store: Tables,
    {
        match std::mem::replace(&mut state.mode, KernelMode::Idle) {
            KernelMode::Antijoin(mut anti) => {
                if let AntiPhase::Unwind {
                    current: Some(owned),
                } = anti.phase
                {
                    self.0.run.buffers.store.release(owned);
                }
                for frame in anti.stack.drain(..) {
                    self.0.run.buffers.store.release(frame.left);
                }
                if let ProbeSpan::Open(span) = anti.span {
                    self.0.kit.leave(span, &[]);
                }
            }
            KernelMode::SelectPair(SelectPairState {
                probe: PairProbeSlot::Active(mut probe),
                ..
            }) => {
                match probe.phase.take() {
                    Some(PairProbePhase::Unwind {
                        current: Some(owned),
                    }) => {
                        self.0.run.buffers.store.release(owned);
                    }
                    Some(PairProbePhase::RunSubgraph { subgraph_nodes, .. }) => {
                        self.clear_temporary_subgraph(subgraph_nodes);
                    }
                    Some(
                        PairProbePhase::Descend { .. } | PairProbePhase::Unwind { current: None },
                    )
                    | None => {}
                }
                for frame in probe.stack.drain(..) {
                    match frame {
                        PendingPairFrame::Select {
                            filtered_source, ..
                        }
                        | PendingPairFrame::SelectUnary {
                            filtered_source, ..
                        } => self.0.run.buffers.store.release(filtered_source),
                        PendingPairFrame::Anti { filtered_left, .. } => {
                            self.0.run.buffers.store.release(filtered_left);
                        }
                    }
                }
            }
            KernelMode::Idle
            | KernelMode::Axis(_)
            | KernelMode::Union { .. }
            | KernelMode::SelectPair(SelectPairState {
                probe: PairProbeSlot::Idle,
                ..
            }) => {}
        }
    }
}
