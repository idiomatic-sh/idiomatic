//! Read a projection through the chosen selection policy.
use super::{KernelExecutionService, ProjectionRun};
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::execute::schema::{KernelProgress, PairBuckets, RestrictedTable};
use crate::kernels::concepts::kernel_projection::interface::KernelProjectionSessionServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::recipe_session::schema::RecipeLookup;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::schema::ProgramNode;
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::schema::NodeAddress;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::keyed::schema::SelectProbe;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort as _;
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
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::run::concepts::writers::interface::{WriterGatherServicePort as _, WritersServicePort};
use crate::run::types::RunPhase;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

impl<'scope, 'r, 't, I, O, D, Store, P, R, Eval> KernelProjectionSessionServicePort<Store>
    for KernelExecutionService<
        ProjectionRun<
            'scope,
            I,
            O,
            Eval,
            Evaluation<'r, D, Store, P, R>,
            &'scope [Store::Reader<'t>],
        >,
    >
where
    D: RunDriverServicePort<Store>,
    Eval: NodePublicationServicePort,
    I: Instruments,
    O: ObservationServicePort
        + KernelPrepareServicePort
        + SelectionWorkerServicePort
        + WorkerPoliciesServicePort,
    Store: Tables + 'r + 't,
    't: 'scope,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Run a restricted select for keyed antijoin probing over the bound source readers.
    fn finish_restricted_select(
        &mut self,
        probe: SelectProbe<'_, Store>,
        handles: &[OnceCell<Store::Table>],
    ) -> Result<RestrictedTable<Store::Table>, OperatorFault> {
        let (run, readers) = (&mut *self.0.run, self.0.readers);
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
            return Ok(RestrictedTable::Absent);
        }
        let selected = readers.get(source).ok_or(OperatorFault::MissingInput)?;
        let shape = node
            .source_shapes
            .get(source)
            .ok_or(OperatorFault::MissingInput)?;
        let buffers = &mut *run.buffers;
        let writers = self.0.owner.policies().writers();
        let filtered = <O::Writers as WritersServicePort>::Gather::from((
            writers,
            FrameLoan(&mut *buffers),
            selected,
        ))
        .gather_keys(shape, term.column, keys)?;
        // Preparation and projection can both fail after gathering. Return the
        // private table to this worker on every result, including early errors.
        let result = (|| {
            let bound = ProgramNode::try_from((run.program, NodeAddress::from(id)))?.0;
            let step = {
                let mut recipes = <Eval::Recipes as WorkerRecipeServicePort>::Session::from((
                    self.0.evaluator.recipes(),
                    FrameLoan(&mut *buffers),
                ));
                if let RecipeLookup::Hit(found) = recipes.cached_recipe(id, bound) {
                    found
                } else {
                    let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
                    let built = self.0.owner.prepare(
                        run.program,
                        id,
                        &shapes,
                        run.inputs.kind_words(),
                        run.resources.symbols(),
                    )?;
                    recipes.store_recipe(id, bound, built)?
                }
            };
            let BoundOperation::Select(selection) = &step.as_ref().0.data else {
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
            let policy = self.0.owner.selection();
            let paths = <<O::Policies as StepPoliciesServicePort>::Paths as SelectionPathsBindingServicePort>::Session::from((self.0.owner.policies().paths(), self.0.owner,
                policy,
                next_readers.as_slice(),
                run.resources,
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
        result.map(RestrictedTable::Present)
    }

    /// Write and publish a select result over the bound `sources`, timing any probed band.
    fn finish_select_readers(
        &mut self,
        select: &Selection,
        args: &SelectArguments,
        bucketed: PairBuckets,
        reaches: [KeyReach; 2],
    ) -> Result<KernelProgress, OperatorFault> {
        let (run, sources) = (&mut *self.0.run, self.0.readers);
        let phase = match run.inputs.phase() {
            RunPhase::File(_) => {
                if ProgramNode::try_from((run.program, NodeAddress::from(run.node)))
                    .map(|bound| bound.0)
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
            self.0
                .kit
                .enter(crate::kernels::constants::SELECT_BAND.into())
        });
        let result = {
            let state = &mut run.buffers.scratch;
            let &slot = state.prepared.get(&run.node).ok_or(OperatorFault::NotRun)?;
            let Some(prepared) = state.prepared_shapes.get(slot.0) else {
                return Err(OperatorFault::NotRun);
            };
            let mut out = <O::Writers as WritersServicePort>::Writer::from((
                self.0.owner.policies().writers(),
                &mut run.buffers.store,
                prepared,
                0.into(),
            ));
            let scratch = SelectScratch {
                seen: &mut state.projected,
                answers: &mut state.answers,
            };
            let policy = self.0.owner.selection();
            let paths = <<O::Policies as StepPoliciesServicePort>::Paths as SelectionPathsBindingServicePort>::Session::from((self.0.owner.policies().paths(), self.0.owner,
                policy,
                sources,
                run.resources,
                &mut out,
                scratch));
            let answer = <O::Binding as SelectionBindingServicePort>::Scan::from((policy, paths))
                .select_rows(SelectSpec {
                    select,
                    args,
                    bucketed: bucketed.0,
                    phase,
                    reaches,
                });
            if let Some(start) = band {
                self.0.kit.leave(start, &[]);
            }
            out.finish_lazy(answer)?
        };
        run.output = run.buffers.store.publish_output(result);
        Ok(KernelProgress::Done)
    }
}
