//! Bind a worker to its catalog, selection and execution policies.
use super::concepts::kernel_execution::interface::KernelExecutionServicePort as _;
use super::interface::KernelsServicePort;
use super::types::{DispatchFrame, KernelOutcome, KernelRun};
use crate::active_kernel::interface::{ActiveKernelServicePort, ActiveKernelSessionServicePort};
use crate::compare::concepts::evaluation_binding::interface::{
    EvaluationBindingServicePort, EvaluatorConstructorServicePort,
};
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::recipe_binding::interface::RecipeBindingServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::run::schema::ProgramNode;

use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::steps::schema::NodeAddress;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::kernel_prepare::types::{CompileScopeId, PreparedStep};
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::types::Evaluation;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// A worker pairs one prepared-recipe policy with the selected execution policies.
#[derive(Clone, Debug)]
pub(super) struct KernelPolicies<I, Recipes, Policies> {
    /// Recorder for each worker activation.
    instruments: I,
    /// Recipe binder chosen by the edge.
    recipes: Recipes,
    /// Execution policies shared by every kernel in the worker.
    policies: Policies,
}

/// Each active step borrows the worker that prepared it and owns its dispatch loan.
#[derive(Clone, Debug)]
pub(super) struct KernelsService<Worker, Frame = ()> {
    /// Owned policies between steps, or the selected worker during a dispatch.
    worker: Worker,
    /// Only an active dispatch has an exclusive frame.
    frame: Frame,
}

impl<I: Instruments, Recipes, Policies> KernelsService<KernelPolicies<I, Recipes, Policies>> {
    /// Store the three choices once for the worker's lifetime.
    pub(super) const fn new(instruments: I, recipes: Recipes, policies: Policies) -> Self {
        Self {
            worker: KernelPolicies {
                instruments,
                recipes,
                policies,
            },
            frame: (),
        }
    }
}

impl<I, Recipes: RecipeBindingServicePort, Policies> OperatorShapeServicePort<OperatorCall>
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
{
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.worker.recipes.shape_of(call, inputs)
    }
}

impl<I: Instruments, Recipes: RecipeBindingServicePort, Policies: ExecutionPoliciesServicePort>
    KernelPrepareServicePort for KernelsService<KernelPolicies<I, Recipes, Policies>>
{
    fn begin_compile_scope(&self) -> CompileScopeId {
        RecipeBindingServicePort::begin_compile_scope(&self.worker.recipes)
    }

    fn end_compile_scope(&self, scope: CompileScopeId) {
        RecipeBindingServicePort::end_compile_scope(&self.worker.recipes, scope);
    }

    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.worker
            .recipes
            .bind(program, node, inputs, kind_words, symbols)
    }
}
impl<I: Instruments, Recipes, Policies> ObservationServicePort
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.worker.instruments
    }
}
impl<I, Recipes: RecipeBindingServicePort, Policies> ScalarBindingsServicePort
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
{
    type Selection = Recipes::Selection;
    fn selected_functions(&self) -> &Self::Selection {
        self.worker.recipes.selected_functions()
    }
}
impl<
    I: Instruments,
    Recipes: RecipeBindingServicePort,
    Policies: ExecutionPoliciesServicePort,
    Store: Tables,
> KernelsServicePort<Store> for KernelsService<KernelPolicies<I, Recipes, Policies>>
where
    Recipes::Selection: ScalarSelectionServicePort + Clone + Send + Sync,
{
    fn prepare_for_run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        let bound = ProgramNode::try_from((program, NodeAddress::from(node)))
            .map(|bound| bound.0)
            .map_err(|_missing| OperatorFault::NotRun)?;
        if let Some(fault) = &bound.fault {
            return Err(fault.clone());
        }
        let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
        self.prepare(program, node, &shapes, kind_words, symbols)
    }

    type Active<'a, D, P, R>
        = KernelsService<&'a Self, DispatchFrame<'a, D, Store, P, R>>
    where
        Self: 'a,
        Store: 'a,
        D: RunDriverServicePort<Store> + 'a,
        P: PlanInputsServicePort<Store> + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<I, Recipes, Policies: ExecutionPoliciesServicePort> PairedBindingServicePort
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
{
    type PairKit =
        <<Policies::Scans as ScanBindingsServicePort>::Paired as PairedBindingServicePort>::PairKit;
    type Matcher =
        <<Policies::Scans as ScanBindingsServicePort>::Paired as PairedBindingServicePort>::Matcher;
    type Policy =
        <<Policies::Scans as ScanBindingsServicePort>::Paired as PairedBindingServicePort>::Policy;
    fn pair_policy(&self) -> &Self::Policy {
        self.worker.policies.scans().paired_columns().pair_policy()
    }
    type Pair<'a, L, R, W, const N: usize>
        = <<Policies::Scans as ScanBindingsServicePort>::Paired as PairedBindingServicePort>::Pair<
        'a,
        L,
        R,
        W,
        N,
    >
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + 'a;
}
impl<I, Recipes, Policies: ExecutionPoliciesServicePort> OrderedSetsBindingServicePort
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
{
    type Outputs = <<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::Outputs;
    fn outputs(&self) -> &Self::Outputs {
        self.worker.policies.scans().sets().outputs()
    }
    type Policy=<<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::Policy;
    fn set_policy(&self) -> &Self::Policy {
        self.worker.policies.scans().sets().set_policy()
    }
    type Session<'scan, 'frame, D, S, P, R>
        = <<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::Session<'scan, 'frame, D, S, P, R>
    where
        Self: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type PairSession<'scan, 'frame, 'l, 'r, D, S, P, R>
        = <<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::PairSession<'scan, 'frame, 'l, 'r, D, S, P, R>
    where
        Self: 'scan,
        'frame: 'scan,
        'l: 'scan,
        'r: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'l + 'r,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type AlignedSession<'scan, 'frame, 'a, D, S, P, R>
        = <<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::AlignedSession<'scan, 'frame, 'a, D, S, P, R>
    where
        Self: 'scan,
        'frame: 'scan,
        'a: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'a,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type AntiOwnedSession<'scan, 'frame, 'l, D, S, P, R>
        = <<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::AntiOwnedSession<'scan, 'frame, 'l, D, S, P, R>
    where
        Self: 'scan,
        'frame: 'scan,
        'l: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'l,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type UnionSession<'scan, 'frame, 'table, D, S, P, R>=<<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::UnionSession<'scan,'frame,'table,D,S,P,R>
    where
    Self:'scan,
    'frame:'scan,
    'table:'scan,
    D:'frame,
    S: Tables + 'frame + 'table,
    P: PlanInputsServicePort<S>+'frame,
    R: FileResourcesServicePort+'frame;
}
impl<I, Recipes, Policies: ExecutionPoliciesServicePort> SelectionWorkerServicePort
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
where
    Self: ObservationServicePort
        + EvaluationBindingServicePort
        + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>,
{
    type Binding = <Policies::Scans as ScanBindingsServicePort>::Selection;
    fn selection(&self) -> &Self::Binding {
        self.worker.policies.scans().selection()
    }
}

impl<I, Recipes, Policies: ExecutionPoliciesServicePort> OutputBindingServicePort
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
where
    Self: ObservationServicePort,
{
    type OutputPolicy = <<Self as OrderedSetsBindingServicePort>::Outputs as OutputBindingServicePort>::OutputPolicy;
    fn output_policy(&self) -> &Self::OutputPolicy {
        self.outputs().output_policy()
    }
    type Base =
        <<Self as OrderedSetsBindingServicePort>::Outputs as OutputBindingServicePort>::Base;
    type Rows =
        <<Self as OrderedSetsBindingServicePort>::Outputs as OutputBindingServicePort>::Rows;
    type Union =
        <<Self as OrderedSetsBindingServicePort>::Outputs as OutputBindingServicePort>::Union;
}
impl<I, Recipes, Policies: ExecutionPoliciesServicePort> WorkerPoliciesServicePort
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
where
    Self: ObservationServicePort,
{
    type Scans = Policies::Scans;
    type Writers = Policies::Writers;
    type Policies = Policies;
    fn policies(&self) -> &Policies {
        &self.worker.policies
    }
}

impl<Policies, Recipes: EvaluationBindingServicePort, I> EvaluationBindingServicePort
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
{
    fn evaluation<'a, W>(&'a self) -> impl EvaluatorConstructorServicePort<'a, W>
    where
        W: ScalarWordsServicePort + 'a,
    {
        self.worker.recipes.evaluation()
    }
}

impl<I, Recipes, Policies: ExecutionPoliciesServicePort> GroupWorkerServicePort
    for KernelsService<KernelPolicies<I, Recipes, Policies>>
{
    type Groups =
        <<Policies::Scans as ScanBindingsServicePort>::Unary as GroupWorkerServicePort>::Groups;
    fn row_groups(&self) -> &Self::Groups {
        self.worker.policies.scans().single_source().row_groups()
    }
}

impl<'a, K, D, S, P, R> ActiveKernelSessionServicePort<'a, S>
    for KernelsService<&'a K, DispatchFrame<'a, D, S, P, R>>
where
    K: KernelPrepareServicePort
        + WorkerPoliciesServicePort
        + OrderedSetsBindingServicePort
        + SelectionWorkerServicePort,
    K::Policies: ExecutionPoliciesServicePort,
    D: RunDriverServicePort<S>,
    S: Tables + 'a,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    fn kernel(self, step: &PreparedStep) -> KernelOutcome<S::Table> {
        type Activation<K> =
            <<K as WorkerPoliciesServicePort>::Policies as StepPoliciesServicePort>::Activation;
        let worker = self.worker;
        let loan = self.frame;
        let run = loan.run;
        let mut frame = Evaluation {
            driver: loan.driver,
            program: run.program,
            node: run.node,
            buffers: loan.buffers.0,
            inputs: loan.inputs,
            resources: loan.resources,
            excluded: run.excluded,
            frame_slots: run.frame_slots,
            primary_reader: loan.primary_reader,
            rows_in: run.rows_in,
            output: run.output,
        };
        let policy = worker.policies().activation();
        let operation = move |request: &PreparedStep| {
            let binding = worker.policies().execution();
            let execution = binding.observer().measure_leaf(
                concat!(module_path!(), stringify!(::execution)).into(),
                || <<K::Policies as ExecutionPoliciesServicePort>::Execution as ExecutionBindingServicePort>::Session::from((binding,worker,&mut frame)),
            );
            let answer = execution.execute(request);
            KernelOutcome {
                answer,
                rows_in: frame.rows_in,
                output: frame.output,
            }
        };
        <Activation<K> as ActiveKernelServicePort>::Session::<'_, S, _>::from((policy, operation))
            .kernel(step)
    }
}

impl<'a, K, D, S: Tables + 'a, P, R>
    From<(
        &'a K,
        &'a D,
        &'a mut P,
        &'a mut R,
        FrameLoan<&'a mut FileBuffers<S>>,
        Option<S::Reader<'a>>,
        KernelRun<'a, S>,
    )> for KernelsService<&'a K, DispatchFrame<'a, D, S, P, R>>
{
    fn from(
        (worker, driver, inputs, resources, buffers, primary_reader, run): (
            &'a K,
            &'a D,
            &'a mut P,
            &'a mut R,
            FrameLoan<&'a mut FileBuffers<S>>,
            Option<S::Reader<'a>>,
            KernelRun<'a, S>,
        ),
    ) -> Self {
        Self {
            worker,
            frame: DispatchFrame {
                driver,
                inputs,
                resources,
                buffers,
                primary_reader,
                run,
            },
        }
    }
}
