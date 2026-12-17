//! Descend into a paired producer and unwind its restricted results.
use super::KernelExecutionService;
use super::Keyed;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::execute::schema::{
    PairDescent, PairProbeOutcome, PairProbeState, RestrictedSelectFrame,
};
use crate::kernels::concepts::kernel_inputs::interface::KernelInputsServicePort;
use crate::kernels::concepts::partner_descent::interface::PartnerDescentServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::DeclaredFieldIndex;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::recipe_session::schema::RecipeLookup;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run_driver::interface::RunDriverServicePort;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::keyed::interface::{KeyedProbeServicePort as _, KeyedServicePort};
use crate::kernels::concepts::keyed::schema::{
    PairProbePhase, PendingPairFrame, ProbeEligibility, ProbePlan, SelectedKey,
};
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort as _;
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort as _;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::types::Evaluation;
use crate::kernels::types::SelectScratch;
use crate::operands::types::FileDomain;
use crate::operands::types::NullKeyPolicy;

use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, Producer};
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::WriterSlot;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

impl<'scope, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
    PartnerDescentServicePort<'r, Store>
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
    /// Descend one `Form::Anti` node during two-source `Select` keyed partner restriction.
    fn descend_pair_anti(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: PairDescent<'r, Store>,
        anti_args: &'r AntijoinArguments,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        let PairDescent {
            target_id,
            target_node,
            target_col,
            keys,
            policy,
        } = descent;
        if let Some(missing) = self.missing_node(target_id, 0.into())? {
            probe.phase = Some(PairProbePhase::Descend {
                target_id,
                target_col,
                keys,
                policy,
            });
            return Ok(Some(missing));
        }
        let left_slot = OnceCell::new();
        let left_reader = self.pull_ready(target_id, 0.into(), &left_slot)?;
        let source_rows = usize::from(left_reader.rows());
        if source_rows != 0 && (source_rows < 128 || keys.len().saturating_mul(4) >= source_rows) {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let Some(left_shape) = target_node.source_shapes.first() else {
            return Err(OperatorFault::MissingInput);
        };
        let filtered_left = <O::Writers as WritersServicePort>::Session::from((
            self.owner.policies().writers(),
            FrameLoan(&mut *self.run.buffers),
        ))
        .gather_keys_ordered(left_shape, &left_reader, target_col, keys, policy)?;
        let filtered_rows = self.run.buffers.store.read(&filtered_left).rows();
        if usize::from(filtered_rows) == 0 {
            self.count_run(target_id);
            probe.phase = Some(PairProbePhase::Unwind {
                current: Some(filtered_left),
            });
            return Ok(None);
        }
        let next_descend = if let (
            Some(left_name),
            Some(right_name),
            Some(Producer::Node(right_id)),
            Some(right_shape),
        ) = (
            anti_args.left_on.first(),
            anti_args.right_on.first(),
            target_node.producers.get(1),
            target_node.source_shapes.get(1),
        ) {
            let left_on =
                ColumnNumber::from(DeclaredFieldIndex::try_from((left_shape, left_name))?);
            let right_on =
                ColumnNumber::from(DeclaredFieldIndex::try_from((right_shape, right_name))?);
            (<Keyed<O> as KeyedServicePort>::Probe::from((
                self.owner.policies().scans().keyed(),
                &*self.run.buffers,
                self.owner.policies().scans().partitions(),
            ))
            .pair_probe_eligibility(
                self.run.program,
                &self.run.inputs.phase(),
                *right_id,
                right_on,
                filtered_rows,
            )? == ProbeEligibility::Eligible)
                .then(|| {
                    let next_keys = self.run.buffers.store.each_key(&filtered_left, left_on);
                    (*right_id, right_on, next_keys)
                })
        } else {
            None
        };
        probe.stack.push(PendingPairFrame::Anti {
            id: target_id,
            node: target_node,
            args: anti_args,
            filtered_left,
        });
        probe.phase = Some(match next_descend {
            Some((next_id, next_col, next_keys)) => PairProbePhase::Descend {
                target_id: next_id,
                target_col: next_col,
                keys: next_keys,
                policy: NullKeyPolicy::KeepNull,
            },
            None => PairProbePhase::Unwind { current: None },
        });
        Ok(None)
    }

    /// Descend one two-source `Form::Select` node during `Select` keyed partner restriction.
    fn descend_pair_select(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: PairDescent<'r, Store>,
        sel_key: SelectedKey<'r>,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        let PairDescent {
            target_id,
            target_node,
            target_col,
            keys,
            policy,
        } = descent;
        let keyed_ord = sel_key.term.source;
        let other_ord = self.order.kept_ordinal(keyed_ord);
        if let Some(missing) = self.missing_node(target_id, keyed_ord)? {
            probe.phase = Some(PairProbePhase::Descend {
                target_id,
                target_col,
                keys,
                policy,
            });
            return Ok(Some(missing));
        }
        let keyed_slot = OnceCell::new();
        let keyed_reader = self.pull_ready(target_id, keyed_ord, &keyed_slot)?;
        let source_rows = usize::from(keyed_reader.rows());
        if source_rows != 0 && (source_rows < 128 || keys.len().saturating_mul(4) >= source_rows) {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let Some(keyed_shape) = target_node.source_shapes.get(usize::from(keyed_ord)) else {
            return Err(OperatorFault::MissingInput);
        };
        let filtered_source = <O::Writers as WritersServicePort>::Session::from((
            self.owner.policies().writers(),
            FrameLoan(&mut *self.run.buffers),
        ))
        .gather_keys_ordered(
            keyed_shape,
            &keyed_reader,
            sel_key.term.column,
            keys,
            policy,
        )?;
        let filtered_rows = self.run.buffers.store.read(&filtered_source).rows();
        if usize::from(filtered_rows) == 0 {
            self.run.buffers.store.release(filtered_source);
            self.count_run(target_id);
            let empty = <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.owner.policies().restricted(), self.owner, self.run.buffers, &[]))
                .empty_table_of(target_id, &target_node.shape)?;
            probe.phase = Some(PairProbePhase::Unwind {
                current: Some(empty),
            });
            return Ok(None);
        }
        let eq_next = if let (Some(step), Some(Producer::Node(other_id))) = (
            target_node.binding.as_ref(),
            target_node.producers.get(usize::from(other_ord)),
        ) && let BoundOperation::Select(inner_sel) = &step.as_ref().as_ref().data
            && let ProbePlan::Keyed(eq_cols) = <Keyed<O> as KeyedServicePort>::Probe::from((
                self.owner.policies().scans().keyed(),
                &*self.run.buffers,
                self.owner.policies().scans().partitions(),
            ))
            .pair_equijoin_columns(
                &inner_sel.candidates,
                other_ord,
                &target_node.source_shapes,
            )
            && <Keyed<O> as KeyedServicePort>::Probe::from((
                self.owner.policies().scans().keyed(),
                &*self.run.buffers,
                self.owner.policies().scans().partitions(),
            ))
            .pair_probe_eligibility(
                self.run.program,
                &self.run.inputs.phase(),
                *other_id,
                eq_cols.partner,
                filtered_rows,
            )? == ProbeEligibility::Eligible
        {
            let next_keys = self
                .run
                .buffers
                .store
                .each_key(&filtered_source, eq_cols.kept);
            Some((*other_id, eq_cols.partner, next_keys))
        } else {
            None
        };
        probe.stack.push(PendingPairFrame::Select {
            id: target_id,
            node: target_node,
            args: sel_key.arguments,
            other_source: other_ord,
            filtered_source,
        });
        probe.phase = Some(match eq_next {
            Some((next_id, next_col, next_keys)) => PairProbePhase::Descend {
                target_id: next_id,
                target_col: next_col,
                keys: next_keys,
                policy: NullKeyPolicy::SkipNull,
            },
            None => PairProbePhase::Unwind { current: None },
        });
        Ok(None)
    }

    /// Execute one restricted derived two-source select frame into a temporary owned table.
    fn run_restricted_pair_table<'t>(
        &mut self,
        frame: RestrictedSelectFrame<'_>,
        spec: SelectSpec<'_>,
        filtered_source: &'t Store::Table,
        other_read: Store::Reader<'t>,
    ) -> Result<Store::Table, OperatorFault>
    where
        Store: 't,
    {
        let slot = <O::Writers as WritersServicePort>::Session::from((
            self.owner.policies().writers(),
            FrameLoan(&mut *self.run.buffers),
        ))
        .ensure_output_slot(WriterSlot::Output(frame.id), &frame.node.shape);
        let st = &mut self.run.buffers.scratch;
        let Some(prepared) = st.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        let filtered_read = self.run.buffers.store.read(filtered_source);
        let readers = self
            .order
            .order_pair_readers(frame.other_source, filtered_read, other_read);
        let mut out = <O::Writers as WritersServicePort>::Writer::from((
            self.owner.policies().writers(),
            &mut self.run.buffers.store,
            prepared,
            0.into(),
        ));
        let scratch = SelectScratch {
            seen: &mut st.projected,
            answers: &mut st.answers,
        };
        let policy = self.owner.selection();
        let paths = <<O::Policies as StepPoliciesServicePort>::Paths as SelectionPathsBindingServicePort>::Session::from((self.owner.policies().paths(), self.owner,
            policy,
            readers.as_slice(),
            self.run.resources,
            &mut out,
            scratch));
        let outcome = <O::Binding as SelectionBindingServicePort>::Scan::from((policy, paths))
            .select_rows(spec);
        out.finish_lazy_table(outcome)
    }

    /// Unwind one `PendingPairFrame::Anti` frame, releasing its owned restricted tables.
    fn unwind_pair_anti(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        filtered_left: Store::Table,
        current: Option<Store::Table>,
    ) -> Result<Store::Table, OperatorFault> {
        let next = if let Some(right_owned) = current {
            let out = {
                let right_read = self.run.buffers.store.read(&right_owned);
                <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.owner.policies().restricted(), self.owner, self.run.buffers, &[right_read]))
                    .finish_restricted_anti(
                        id,
                        node,
                        args,
                        &filtered_left,
                        node.profile.file_domain,
                    )
            };
            self.run.buffers.store.release(right_owned);
            out
        } else {
            let slot = OnceCell::new();
            match self.pull_ready(id, 1.into(), &slot) {
                Ok(fallback) => {
                    <<O::Policies as StepPoliciesServicePort>::Restricted as RestrictedBindingServicePort>::Session::from((self.owner.policies().restricted(), self.owner, self.run.buffers, &[fallback]))
                        .finish_restricted_anti(
                            id,
                            node,
                            args,
                            &filtered_left,
                            node.profile.file_domain,
                        )
                }
                Err(fault) => Err(fault),
            }
        };
        self.run.buffers.store.release(filtered_left);
        let table = next?;
        self.count_run(id);
        Ok(table)
    }

    /// Unwind one `PendingPairFrame::Select` frame, releasing its owned restricted tables.
    fn unwind_pair_select(
        &mut self,
        frame: RestrictedSelectFrame<'_>,
        filtered_source: Store::Table,
        current: Option<Store::Table>,
    ) -> Result<Store::Table, OperatorFault> {
        let step_result = {
            let mut recipes = <Eval::Recipes as WorkerRecipeServicePort>::Session::from((
                self.evaluator.recipes(),
                FrameLoan(&mut *self.run.buffers),
            ));
            if let RecipeLookup::Hit(found) = recipes.cached_recipe(frame.id, frame.node) {
                Ok(found)
            } else {
                let shapes = frame.node.source_shapes.iter().collect::<Vec<_>>();
                self.owner
                    .prepare(
                        self.run.program,
                        frame.id,
                        &shapes,
                        self.run.inputs.kind_words(),
                        self.run.resources.symbols(),
                    )
                    .and_then(|built| recipes.store_recipe(frame.id, frame.node, built))
            }
        };
        let phase = if frame.node.profile.file_domain == FileDomain::SingleFileClean {
            PairPhase::SingleFileClean
        } else {
            PairPhase::SingleFile
        };
        let result = step_result.and_then(|step| {
            let BoundOperation::Select(selection) = &step.as_ref().as_ref().data else {
                return Err(OperatorFault::WrongOperation);
            };
            let spec = SelectSpec {
                select: selection,
                args: frame.args,
                bucketed: [None, None],
                phase,
                reaches: [KeyReach::EveryPiece; 2],
            };
            if let Some(other_owned) = current.as_ref() {
                let other_read = self.run.buffers.store.read(other_owned);
                self.run_restricted_pair_table(frame, spec, &filtered_source, other_read)
            } else {
                let slot = OnceCell::new();
                let other_read = self.pull_ready(frame.id, frame.other_source, &slot)?;
                self.run_restricted_pair_table(frame, spec, &filtered_source, other_read)
            }
        });
        if let Some(other_owned) = current {
            self.run.buffers.store.release(other_owned);
        }
        self.run.buffers.store.release(filtered_source);
        let table = result?;
        self.count_run(frame.id);
        Ok(table)
    }

    /// Unwind one top frame of `probe.stack`, returning `NeedNode` if a fallback input is absent.
    fn unwind_one_pair_frame(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        current: Option<Store::Table>,
    ) -> Result<Option<PairProbeOutcome<Store::Table>>, OperatorFault> {
        match probe.stack.last() {
            Some(PendingPairFrame::Anti { id: frame_id, .. }) => {
                let missing_id = *frame_id;
                if current.is_none()
                    && let Some(missing) = self.missing_node(missing_id, 1.into())?
                {
                    probe.phase = Some(PairProbePhase::Unwind { current });
                    return Ok(Some(PairProbeOutcome::NeedNode(missing)));
                }
                let Some(PendingPairFrame::Anti {
                    id,
                    node,
                    args,
                    filtered_left,
                }) = probe.stack.pop()
                else {
                    return Err(OperatorFault::NotRun);
                };
                let table = self.unwind_pair_anti(id, node, args, filtered_left, current)?;
                probe.phase = Some(PairProbePhase::Unwind {
                    current: Some(table),
                });
                Ok(None)
            }
            Some(PendingPairFrame::Select {
                id: frame_id,
                other_source: frame_other,
                ..
            }) => {
                let (missing_id, missing_ord) = (*frame_id, *frame_other);
                if current.is_none()
                    && let Some(missing) = self.missing_node(missing_id, missing_ord)?
                {
                    probe.phase = Some(PairProbePhase::Unwind { current });
                    return Ok(Some(PairProbeOutcome::NeedNode(missing)));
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
                let table = self.unwind_pair_select(frame, filtered_source, current)?;
                probe.phase = Some(PairProbePhase::Unwind {
                    current: Some(table),
                });
                Ok(None)
            }
            None => Ok(Some(match current {
                Some(owned) => PairProbeOutcome::Restricted(owned),
                None => PairProbeOutcome::Fallback,
            })),
        }
    }
}
