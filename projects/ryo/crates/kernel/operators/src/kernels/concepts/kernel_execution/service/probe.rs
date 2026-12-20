//! Select a probe strategy and resolve missing partners.
use super::Keyed;
use super::Partitions;
use super::{ExecutionRun, KernelExecutionService};
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::execute::schema::{
    KernelMode, KernelProgress, KernelState, PairDescent, PairPartner, PairProbeOutcome,
    PairProbeSlot, PairProbeState, PrimaryBucket, RestrictedSelectFrame, SelectPairState,
    SubgraphDescent,
};
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort as _;
use crate::kernels::concepts::partner_descent::interface::PartnerDescentServicePort as _;
use crate::kernels::concepts::partner_probe::interface::PartnerProbeServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort as _;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::recipe_session::schema::RecipeLookup;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::schema::ProgramNode;
use crate::run::types::Publication;
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::schema::NodeAddress;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::keyed::interface::{KeyedProbeServicePort as _, KeyedServicePort};
use crate::kernels::concepts::keyed::schema::{Form, PairProbePhase, ProbeEligibility, ProbePlan};
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::kernels::concepts::partition_binding::schema::{
    PartitionEntry, PartitionLookup, SlotAvailability,
};
use crate::kernels::concepts::partition_filter::interface::PartitionFilterServicePort;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort as _;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort as _;
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort as _;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::types::Evaluation;
use crate::kernels::types::SelectScratch;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::collections::operators::select::types::Selection;

use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, Producer, StepScope};
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::{
    NativeKeyedServicePort, NativePartnerProbeServicePort as _,
};
use crate::run::concepts::native_keyed::schema::BucketedScan;
use crate::run::concepts::native_keyed::schema::NativePartner;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort as _;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::{NodeRows, NodeTable, TableHandle, WriterSlot};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{KeyReach, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Whether `partner` of `node` merits keyed partner descent before falling back to full pull.
fn is_pair_probe_candidate(
    program: &crate::prepare::types::PreparedProgram,
    node: &BoundNode,
    partner: SourceOrdinal,
) -> bool {
    matches!(
        node.producers.get(usize::from(partner)),
        Some(Producer::Node(partner_id))
            if program
                .as_ref()
                .nodes
                .get(NodeAddress::from(*partner_id).0)
                .is_some_and(|target| {
                    target.profile.probe_reachable
                        == crate::prepare::types::ProbeReachability::HeavyPartition
                        || target.profile.unfiltered_scan
                            == crate::prepare::types::ScanSelectivity::Unfiltered
                        || (matches!(
                            target.call,
                            crate::operator_catalog::types::OperatorCall::Select(_)
                        ) && target.producers.len() == 1)
                })
    )
}

impl<'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order> PartnerProbeServicePort<'r, Store, I>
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
    O: ObservationServicePort
        + KernelPrepareServicePort
        + WorkerPoliciesServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Execute the restricted boundary `Select` of a closed partition-keyed subgraph.
    fn run_partition_entry_select(
        &mut self,
        entry: &PartitionEntry<'_>,
        filtered_source: &Store::Table,
    ) -> Result<Option<Store::Table>, OperatorFault> {
        let step = {
            let mut recipes = <Eval::Recipes as WorkerRecipeServicePort>::Session::from((
                self.0.evaluator.recipes(),
                FrameLoan(&mut *self.0.run.buffers),
            ));
            if let RecipeLookup::Hit(found) =
                recipes.cached_recipe(entry.entry_id, entry.entry_node)
            {
                found
            } else {
                let shapes = entry.entry_node.source_shapes.iter().collect::<Vec<_>>();
                let built = self.0.owner.prepare(
                    self.0.run.program,
                    entry.entry_id,
                    &shapes,
                    self.0.run.inputs.kind_words(),
                    self.0.run.resources.symbols(),
                )?;
                recipes.store_recipe(entry.entry_id, entry.entry_node, built)?
            }
        };
        let BoundOperation::Select(selection) = &step.as_ref().0.data else {
            return Err(OperatorFault::WrongOperation);
        };
        let spec = SelectSpec {
            select: selection,
            args: entry.entry_args,
            bucketed: [None, None],
            phase: PairPhase::SingleFileClean,
            reaches: [KeyReach::EveryPiece; 2],
        };
        if entry.entry_node.producers.len() == 2 {
            let other_source = self.0.order.kept_ordinal(entry.keyed_source);
            let frame = RestrictedSelectFrame {
                id: entry.entry_id,
                node: entry.entry_node,
                args: entry.entry_args,
                other_source,
            };
            self.run_restricted_pair_table(frame, spec, filtered_source, None)
                .map(Some)
        } else {
            let writers = self.0.owner.policies().writers();
            let slot = <O::Writers as WritersServicePort>::Session::from((
                writers,
                FrameLoan(&mut *self.0.run.buffers),
            ))
            .ensure_output_slot(WriterSlot::Output(entry.entry_id), &entry.entry_node.shape);
            let st = &mut self.0.run.buffers.scratch;
            let Some(prepared) = st.prepared_shapes.get(slot.0) else {
                return Err(OperatorFault::NotRun);
            };
            let filtered_read = self.0.run.buffers.store.read(filtered_source);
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
            let paths = <<O::Policies as StepPoliciesServicePort>::Paths as SelectionPathsBindingServicePort>::Session::from((self.0.owner.policies().paths(), self.0.owner,
                policy,
                std::slice::from_ref(&filtered_read),
                self.0.run.resources,
                &mut out,
                scratch));
            let outcome = <O::Binding as SelectionBindingServicePort>::Scan::from((policy, paths))
                .select_rows(spec);
            out.finish_lazy(outcome).map(Into::into)
        }
    }

    /// Restrict and install the boundary `Select` entry of a closed partition-keyed subgraph.
    fn descend_partition_subgraph(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: SubgraphDescent<Store>,
        entry: PartitionEntry<'r>,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        let SubgraphDescent {
            target_id,
            target_col,
            keys,
            policy,
        } = descent;
        for ext_id in entry.external_nodes {
            if matches!(
                NodeRows::from((&*self.0.run.buffers, *ext_id)),
                NodeRows::Absent
            ) {
                probe.phase = Some(PairProbePhase::Descend {
                    target_id,
                    target_col,
                    keys,
                    policy,
                });
                return Ok(Some(*ext_id));
            }
        }
        if <Partitions<O> as PartitionBindingServicePort>::Probe::from((
            self.0.owner.policies().scans().partitions(),
            &*self.0.run.buffers,
        ))
        .slots(entry.subgraph_nodes)
            != SlotAvailability::Vacant
        {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let keyed_slot = OnceCell::new();
        let keyed_reader = self.pull_ready(entry.entry_id, entry.keyed_source, &keyed_slot)?;
        let mut filter = <Partitions<O> as PartitionBindingServicePort>::Filter::from((
            self.0.owner.policies().scans().partitions(),
            FrameLoan(&mut *self.0.run.buffers),
            &keyed_reader,
        ));
        let filtered =
            PartitionFilterServicePort::restrict_source(&mut filter, &entry, keys, policy)?;
        drop(filter);
        let filtered_source = match filtered {
            NodeTable::Absent => {
                probe.phase = Some(PairProbePhase::Unwind { current: None });
                return Ok(None);
            }
            NodeTable::Materialized(table) => table,
            NodeTable::Empty => {
                Eval::Session::from((self.0.evaluator, FrameLoan(&mut *self.0.run.buffers)))
                    .install(
                        entry.entry_id,
                        Publication(NodeTable::Empty),
                        StepScope::PerFile,
                    );
                self.count_run(entry.entry_id);
                probe.phase = Some(PairProbePhase::RunSubgraph {
                    target_id,
                    subgraph_nodes: entry.subgraph_nodes,
                });
                return Ok(Some(target_id));
            }
        };
        let built_table = self.run_partition_entry_select(&entry, &filtered_source);
        self.0.run.buffers.store.release(filtered_source);
        let installed = match built_table? {
            None => NodeTable::Empty,
            Some(table) => {
                if usize::from(self.0.run.buffers.store.read(&table).rows()) == 0 {
                    self.0.run.buffers.store.release(table);
                    NodeTable::Empty
                } else {
                    NodeTable::Materialized(TableHandle::Owned(table))
                }
            }
        };
        Eval::Session::from((self.0.evaluator, FrameLoan(&mut *self.0.run.buffers))).install(
            entry.entry_id,
            Publication(installed),
            StepScope::PerFile,
        );
        self.count_run(entry.entry_id);
        probe.phase = Some(PairProbePhase::RunSubgraph {
            target_id,
            subgraph_nodes: entry.subgraph_nodes,
        });
        Ok(Some(target_id))
    }

    /// Advance iterative keyed partner restriction for a two-source `Call::Select`.
    #[cold]
    #[inline(never)]
    fn advance_pair_probe(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
    ) -> Result<PairProbeOutcome<Store::Table>, OperatorFault> {
        loop {
            match probe.phase.take() {
                Some(PairProbePhase::Descend {
                    target_id,
                    target_col,
                    keys,
                    policy,
                }) => {
                    if probe.stack.len() >= 8 {
                        probe.phase = Some(PairProbePhase::Unwind { current: None });
                        continue;
                    }
                    let key_rows = RowCount::from(keys.len());
                    let partitions = self.0.owner.policies().scans().partitions();
                    let program = self.0.run.program;
                    let phase = self.0.run.inputs.phase();
                    let ProbePlan::Keyed(target) = <Keyed<O> as KeyedServicePort>::Probe::from((
                        self.0.owner.policies().scans().keyed(),
                        &*self.0.run.buffers,
                        partitions,
                    ))
                    .pair_probe_target(program, &phase, target_id, target_col, key_rows)?
                    else {
                        let partition =
                            <Partitions<O> as PartitionBindingServicePort>::Probe::from((
                                partitions,
                                &*self.0.run.buffers,
                            ))
                            .lookup(program, &phase, target_id, target_col, key_rows);
                        if let PartitionLookup::Ready(entry) = partition {
                            let sub = SubgraphDescent {
                                target_id,
                                target_col,
                                keys,
                                policy,
                            };
                            if let Some(missing) =
                                self.descend_partition_subgraph(probe, sub, entry)?
                            {
                                return Ok(PairProbeOutcome::NeedNode(missing));
                            }
                            continue;
                        }
                        probe.phase = Some(PairProbePhase::Unwind { current: None });
                        continue;
                    };
                    let descent = PairDescent {
                        target_id: target.id,
                        target_node: target.node,
                        target_col,
                        keys,
                        policy,
                    };
                    let suspended = match target.form {
                        Form::Anti(anti_args) => {
                            self.descend_pair_anti(probe, descent, anti_args)?
                        }
                        Form::Select(sel_key) => {
                            self.descend_pair_select(probe, descent, sel_key)?
                        }
                        Form::Union(_) => {
                            probe.phase = Some(PairProbePhase::Unwind { current: None });
                            None
                        }
                    };
                    if let Some(missing) = suspended {
                        return Ok(PairProbeOutcome::NeedNode(missing));
                    }
                }
                Some(PairProbePhase::RunSubgraph {
                    target_id,
                    subgraph_nodes,
                }) => {
                    let buffers = &mut *self.0.run.buffers;
                    let owned = match NodeTable::from((&*buffers, target_id)) {
                        NodeTable::Materialized(tbl) => Some(tbl),
                        NodeTable::Empty => {
                            let node =
                                ProgramNode::try_from((self.0.run.program, target_id.into()))?.0;
                            Some(
                                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.0.owner.policies().restricted(), self.0.owner, buffers, &[]))
                                    .empty_table_of(target_id, &node.shape)?,
                            )
                        }
                        NodeTable::Absent => None,
                    };
                    self.clear_temporary_subgraph(subgraph_nodes);
                    probe.phase = Some(PairProbePhase::Unwind { current: owned });
                }
                Some(PairProbePhase::Unwind { current }) => {
                    if let Some(outcome) = self.unwind_one_pair_frame(probe, current)? {
                        return Ok(outcome);
                    }
                }
                None => return Ok(PairProbeOutcome::Fallback),
            }
        }
    }

    /// Attempt or resume keyed restriction of a derived partner node for a two-source `Select`.
    #[cold]
    #[inline(never)]
    fn try_select_pair_probe(
        &mut self,
        node: &'r BoundNode,
        select: &Selection,
        partner: SourceOrdinal,
        kept_ord: SourceOrdinal,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<PairProbeOutcome<Store::Table>, OperatorFault> {
        if let KernelMode::SelectPair(pair) = &mut state.mode
            && let PairProbeSlot::Active(probe) = &mut pair.probe
        {
            let outcome = self.advance_pair_probe(probe)?;
            if !matches!(outcome, PairProbeOutcome::NeedNode(_)) {
                pair.probe = PairProbeSlot::Idle;
            }
            return Ok(outcome);
        }
        let Some(Producer::Node(partner_id)) = node.producers.get(usize::from(partner)) else {
            return Ok(PairProbeOutcome::Fallback);
        };
        if !matches!(
            NodeRows::from((&*self.0.run.buffers, *partner_id)),
            NodeRows::Absent
        ) {
            return Ok(PairProbeOutcome::Fallback);
        }
        let ProbePlan::Keyed(eq_cols) = <Keyed<O> as KeyedServicePort>::Probe::from((
            self.0.owner.policies().scans().keyed(),
            &*self.0.run.buffers,
            self.0.owner.policies().scans().partitions(),
        ))
        .pair_equijoin_columns(&select.candidates, partner, &node.source_shapes) else {
            return Ok(PairProbeOutcome::Fallback);
        };
        let Some(kept_table) = self.primary_table(node, kept_ord) else {
            return Ok(PairProbeOutcome::Fallback);
        };
        let kept_rows = self.0.run.buffers.store.read(kept_table).rows();
        if <Keyed<O> as KeyedServicePort>::Probe::from((
            self.0.owner.policies().scans().keyed(),
            &*self.0.run.buffers,
            self.0.owner.policies().scans().partitions(),
        ))
        .pair_probe_eligibility(
            self.0.run.program,
            &self.0.run.inputs.phase(),
            *partner_id,
            eq_cols.partner,
            kept_rows,
        )? != ProbeEligibility::Eligible
        {
            return Ok(PairProbeOutcome::Fallback);
        }
        let keys = self.0.run.buffers.store.each_key(kept_table, eq_cols.kept);
        let next = Box::new(PairProbeState {
            phase: Some(PairProbePhase::Descend {
                target_id: *partner_id,
                target_col: eq_cols.partner,
                keys,
                policy: NullKeyPolicy::SkipNull,
            }),
            stack: Vec::new(),
        });
        let pair = match &mut state.mode {
            KernelMode::SelectPair(pair) => {
                pair.probe = PairProbeSlot::Active(next);
                pair
            }
            KernelMode::Idle
            | KernelMode::Axis(_)
            | KernelMode::Antijoin(_)
            | KernelMode::Union { .. } => {
                state.mode = KernelMode::SelectPair(SelectPairState {
                    partner,
                    primary_bucket: PrimaryBucket::Unbucketed,
                    probe: PairProbeSlot::Active(next),
                });
                let KernelMode::SelectPair(pair) = &mut state.mode else {
                    return Err(OperatorFault::NotRun);
                };
                pair
            }
        };
        let PairProbeSlot::Active(probe) = &mut pair.probe else {
            return Err(OperatorFault::NotRun);
        };
        let outcome = self.advance_pair_probe(probe)?;
        if !matches!(outcome, PairProbeOutcome::NeedNode(_)) {
            pair.probe = PairProbeSlot::Idle;
        }
        Ok(outcome)
    }

    /// Resolve the non-native pair partner reader via bucket scan, heavy partition probe, or pull.
    fn resolve_pair_partner(
        &mut self,
        node: &'r BoundNode,
        select: &Selection,
        partner: SourceOrdinal,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<PairPartner<'r, Store>, OperatorFault> {
        let kept_ord = self.0.order.kept_ordinal(partner);
        let owner = self.0.run.node;
        let partner_slot = &self.0.run.frame_slots[1];
        let probe_active = matches!(
            &state.mode,
            KernelMode::SelectPair(SelectPairState {
                probe: PairProbeSlot::Active(_),
                ..
            })
        );
        let native = if probe_active {
            NativePartner::Declined
        } else {
            let kept = self
                .0
                .run
                .primary_reader
                .take()
                .ok_or(OperatorFault::MissingInput)?;
            let probed = Native::PartnerProbe::from((self.0.native, &mut *self.0.run, &kept))
                .partner(select.into(), partner, partner_slot);
            self.0.run.primary_reader = Some(kept);
            probed?
        };
        match native {
            NativePartner::Matched(reader) => {
                return Ok(PairPartner::Ready {
                    reader,
                    bucket: None,
                });
            }
            NativePartner::Empty => {
                self.0.run.output = NodeTable::Empty;
                return Ok(PairPartner::Suspend(KernelProgress::Done));
            }
            NativePartner::Declined => {}
        }
        let bucket = if probe_active {
            BucketedScan::Declined
        } else {
            Native::Probe::from((self.0.native, &mut *self.0.run)).select_bucket(
                partner,
                select.into(),
                partner_slot,
            )?
        };
        match bucket {
            BucketedScan::Matched(bucketed) => {
                return Ok(PairPartner::Ready {
                    reader: bucketed.reader,
                    bucket: Some(bucketed.column),
                });
            }
            BucketedScan::Empty => {
                self.0.run.output = NodeTable::Empty;
                return Ok(PairPartner::Suspend(KernelProgress::Done));
            }
            BucketedScan::Declined => {}
        }
        let probe_candidate =
            probe_active || is_pair_probe_candidate(self.0.run.program, node, partner);
        let outcome = if probe_candidate {
            self.try_select_pair_probe(node, select, partner, kept_ord, state)?
        } else {
            PairProbeOutcome::Fallback
        };
        match outcome {
            PairProbeOutcome::NeedNode(id) => {
                Ok(PairPartner::Suspend(KernelProgress::NeedNode(id)))
            }
            PairProbeOutcome::Restricted(restricted) => {
                let table = partner_slot.get_or_init(|| restricted);
                self.0.run.buffers.scratch.temporaries.push(table.clone());
                Ok(PairPartner::Ready {
                    reader: self.0.run.buffers.store.read(table),
                    bucket: None,
                })
            }
            PairProbeOutcome::Fallback => {
                if let Some(id) = self.missing_node(owner, partner)? {
                    return Ok(PairPartner::Suspend(KernelProgress::NeedNode(id)));
                }
                Ok(PairPartner::Ready {
                    reader: self.pull_ready(owner, partner, partner_slot)?,
                    bucket: None,
                })
            }
        }
    }
}
