//! Read a projection through the chosen selection policy.
use super::KernelExecutionService;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::execute::schema::KernelProgress;
use crate::kernels::concepts::kernel_projection::interface::KernelProjectionServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::recipe_session::schema::RecipeLookup;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::schema::NodeAddress;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::keyed::schema::SelectProbe;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort as _;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::types::Evaluation;
use crate::kernels::types::SelectScratch;
use crate::operands::types::{FileDomain, ProbeMark};
use crate::operator_catalog::collections::operators::select::types::Selection;

use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::RunPhase;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

impl<'scope, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
    KernelProjectionServicePort<Store>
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
        + SelectionWorkerServicePort
        + WorkerPoliciesServicePort,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Run a restricted select for keyed antijoin probing over already-opened source readers.
    fn finish_restricted_select(
        &mut self,
        probe: SelectProbe<'_, Store>,
        readers: &[Store::Reader<'_>],
        handles: &[OnceCell<Store::Table>],
    ) -> Result<Option<Store::Table>, OperatorFault> {
        let SelectProbe {
            id,
            node,
            selection_key,
            keys,
        } = probe;
        let term = selection_key.term;
        // Use the existing readers to decide whether gathering can shrink this selection.
        let source = usize::from(term.source);
        let source_rows = readers
            .iter()
            .map(|reader| usize::from(reader.rows()))
            .min()
            .ok_or(OperatorFault::MissingInput)?;
        if source_rows != 0 && keys.len() >= source_rows {
            return Ok(None);
        }
        let selected = readers.get(source).ok_or(OperatorFault::MissingInput)?;
        let shape = node
            .source_shapes
            .get(source)
            .ok_or(OperatorFault::MissingInput)?;
        let buffers = &mut *self.run.buffers;
        let writers = self.owner.policies().writers();
        let filtered =
            <O::Writers as WritersServicePort>::Session::from((writers, FrameLoan(&mut *buffers)))
                .gather_keys(shape, selected, term.column, keys)?;
        // Preparation and projection can both fail after gathering. Return the
        // private table to this worker on every result, including early errors.
        let result = (|| {
            let bound = <&BoundNode>::try_from((self.run.program, NodeAddress::from(id)))?;
            let step = {
                let mut recipes = <Eval::Recipes as WorkerRecipeServicePort>::Session::from((
                    self.evaluator.recipes(),
                    FrameLoan(&mut *buffers),
                ));
                if let RecipeLookup::Hit(found) = recipes.cached_recipe(id, bound) {
                    found
                } else {
                    let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
                    let built = self.owner.prepare(
                        self.run.program,
                        id,
                        &shapes,
                        self.run.inputs.kind_words(),
                        self.run.resources.symbols(),
                    )?;
                    recipes.store_recipe(id, bound, built)?
                }
            };
            let BoundOperation::Select(selection) = &step.as_ref().as_ref().data else {
                return Err(OperatorFault::WrongOperation);
            };
            let state = &mut buffers.scratch;
            let prepared = state
                .prepared
                .get(&id)
                .and_then(|slot| state.prepared_shapes.get(slot.0))
                .ok_or(OperatorFault::NotRun)?;
            let mut next_readers = Vec::with_capacity(handles.len());
            for (index, slot) in handles.iter().enumerate() {
                let table = if index == source {
                    Some(&filtered)
                } else {
                    slot.get()
                };
                if let Some(input) = table {
                    next_readers.push(buffers.store.read(input));
                }
            }
            let mut out = <O::Writers as WritersServicePort>::Writer::from((
                writers,
                &mut buffers.store,
                prepared,
                0.into(),
            ));
            let scratch = SelectScratch {
                seen: &mut state.projected,
                answers: &mut state.answers,
            };
            let policy = self.owner.selection();
            let paths = <<O::Policies as StepPoliciesServicePort>::Paths as SelectionPathsBindingServicePort>::Session::from((self.owner.policies().paths(), self.owner,
                policy,
                next_readers.as_slice(),
                self.run.resources,
                &mut out,
                scratch));
            let outcome = <O::Binding as SelectionBindingServicePort>::Scan::from((policy, paths))
                .select_rows(SelectSpec {
                    select: selection,
                    args: selection_key.arguments,
                    bucketed: [None, None],
                    phase: PairPhase::SingleFile,
                    reaches: [KeyReach::EveryPiece; 2],
                });
            out.finish_lazy_table(outcome)
        })();
        buffers.store.release(filtered);
        result.map(Some)
    }

    /// Write and publish a select result over opened `sources`, timing any probed band.
    fn finish_select_readers(
        &mut self,
        select: &Selection,
        args: &SelectArguments,
        sources: &[Store::Reader<'_>],
        bucketed: [Option<ColumnNumber>; 2],
        reaches: [KeyReach; 2],
    ) -> Result<KernelProgress, OperatorFault> {
        let phase = match self.run.inputs.phase() {
            RunPhase::File(_) => {
                if <&BoundNode>::try_from((self.run.program, NodeAddress::from(self.run.node)))
                    .is_ok_and(|bound| bound.profile.file_domain == FileDomain::SingleFileClean)
                {
                    PairPhase::SingleFileClean
                } else {
                    PairPhase::SingleFile
                }
            }
            RunPhase::AfterLastFile(_) => PairPhase::CrossFile,
        };
        let band = matches!(args.probe, ProbeMark::Probed(_)).then(|| {
            self.kit
                .enter(crate::kernels::constants::SELECT_BAND.into())
        });
        let result = {
            let state = &mut self.run.buffers.scratch;
            let &slot = state
                .prepared
                .get(&self.run.node)
                .ok_or(OperatorFault::NotRun)?;
            let Some(prepared) = state.prepared_shapes.get(slot.0) else {
                return Err(OperatorFault::NotRun);
            };
            let mut out = <O::Writers as WritersServicePort>::Writer::from((
                self.owner.policies().writers(),
                &mut self.run.buffers.store,
                prepared,
                0.into(),
            ));
            let scratch = SelectScratch {
                seen: &mut state.projected,
                answers: &mut state.answers,
            };
            let policy = self.owner.selection();
            let paths = <<O::Policies as StepPoliciesServicePort>::Paths as SelectionPathsBindingServicePort>::Session::from((self.owner.policies().paths(), self.owner,
                policy,
                sources,
                self.run.resources,
                &mut out,
                scratch));
            let answer = <O::Binding as SelectionBindingServicePort>::Scan::from((policy, paths))
                .select_rows(SelectSpec {
                    select,
                    args,
                    bucketed,
                    phase,
                    reaches,
                });
            if let Some(start) = band {
                self.kit.leave(start, &[]);
            }
            out.finish_lazy(answer)?.into()
        };
        self.run.output = self.run.buffers.store.publish_output(result);
        Ok(KernelProgress::Done)
    }
}
