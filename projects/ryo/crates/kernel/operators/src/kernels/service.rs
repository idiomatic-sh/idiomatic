//! Bind a worker to its catalog, selection and execution policies.
use super::concepts::kernel_execution::interface::KernelExecutionServicePort;
use super::interface::KernelsServicePort;
use super::types::{DispatchFrame, KernelOutcome, KernelRun};
use crate::active_kernel::interface::ActiveKernelServicePort;
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::compare::concepts::evaluation_binding::interface::{
    EvaluationBindingServicePort, EvaluatorConstructorServicePort,
};
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::kernel_binding::interface::KernelBindingServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::interface::CompareServicePort;
use crate::compare::types::PredicateOutcome;
use crate::compare::types::Scalar;
use crate::compare::types::{BoundComparison, Function};
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::select_uniqueness::{
    schema::BoundProjectionFacts, types::RowDelivery,
};
use crate::kernels::concepts::selection_access::types::{AccessPath, PredicateAdmission};
use crate::kernels::concepts::selection_compiler::interface::SelectionCompilerServicePort;
use crate::kernels::concepts::traversal_binding::interface::TraversalBindingServicePort;
use crate::kernels::concepts::traversal_binding::types::OrderedLoanService;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::operator_catalog::collections::operators::select::types::Multiplicity;
use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::types::FileBuffers;
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::steps::schema::NodeAddress;
use ryo_table::table_write::interface::TableWriteServicePort;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::recipe::interface::RecipeServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::kernels::concepts::selection_access::interface::SelectionAccessServicePort;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::types::Evaluation;
use crate::kernels::types::SelectionPolicies;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::select::types::{Candidates, Selection};
use crate::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::concepts::operator_selection::interface::OperatorSelectionServicePort;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Concrete kernel set shared by all nodes of one graph.
#[derive(Clone, Debug)]
pub(super) struct KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns> {
    /// Services retained for every kernel invocation.
    policies: Policies,
    /// Candidate planning and access policy for this worker.
    select: Select,
    /// Duplicate handling selected by the caller.
    uniqueness: Uniqueness,
    /// Scalar evaluation supplied by the composition root.
    compare: C,
    /// Resolve literals for this worker.
    binder: Binder,
    /// Operator recipes selected with the worker.
    operators: Ops,
    /// Scalar operations bound to the worker's selected instrumentation.
    instruments: I,
    /// Scalar selection supplied by the caller for this worker.
    items: Fns,
}
impl<Policies: ExecutionPoliciesServicePort, C, I, Binder, Select, Uniqueness, Ops, Fns>
    KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Ops: Clone,
    Fns: Clone,
    C: ScalarBindingsServicePort<Selection = Fns>,
    I: Instruments,
{
    /// Retain the selected bindings for preparation and execution in the same worker.
    pub(super) fn new(
        catalog: &impl OperatorSelectionServicePort<Items = Ops>,
        compare: C,
        binder: Binder,
        instruments: I,
        select: Select,
        uniqueness: Uniqueness,
        policies: Policies,
    ) -> Self {
        let items = compare.selected_functions().clone();
        Self {
            compare,
            binder,
            operators: catalog.selected_operators().clone(),
            select,
            uniqueness,
            policies,
            items,
            instruments,
        }
    }
}

impl<
    Policies,
    Select,
    Uniqueness,
    C,
    I,
    Binder: BindingServicePort,
    Ops: OperatorBindingsServicePort,
    Fns,
> OperatorShapeServicePort<OperatorCall>
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.operators.shape_of(call, inputs)
    }
}

impl<
    Policies,
    Select,
    Uniqueness,
    C,
    I,
    Binder: BindingServicePort,
    Ops: OperatorBindingsServicePort,
    Fns,
> RecipeServicePort<OperatorCall>
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn bind_item(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.bind_selected(self.operators.bind_item(call, inputs)?, symbols)
    }

    fn bind_selected(
        &self,
        selection: SelectedRecipe,
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        match selection {
            SelectedRecipe::Ready(step) => Ok(step),
            SelectedRecipe::Rows(shared) => {
                let arguments = shared.as_ref();
                let mut rows = Vec::with_capacity(arguments.rows.len());
                for row in &arguments.rows {
                    if row.cells.len() != arguments.columns.len() {
                        return Err(OperatorFault::LiteralRowWidth);
                    }
                    rows.push(
                        row.cells
                            .iter()
                            .map(|text| {
                                self.binder
                                    .literals()
                                    .intern(symbols, text.as_ref().as_bytes().into())
                            })
                            .collect(),
                    );
                }

                Ok(PreparedStep::from((
                    OperatorName::Rows,
                    BoundOperation::Rows(rows.into()),
                )))
            }
        }
    }
}
impl<Policies, Select, Uniqueness, C, I: Instruments, Binder, Ops, Fns: ScalarSelectionServicePort>
    ObservationServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<
    Policies: ExecutionPoliciesServicePort,
    Store: Tables,
    Planner: SelectExecutionServicePort,
    Select: SelectionAccessServicePort,
    Uniqueness: SelectUniquenessServicePort,
    C: CompareServicePort + EvaluationBindingServicePort + Clone + Send + Sync,
    I: Instruments,
    Binder: BindingServicePort,
    Ops: OperatorBindingsServicePort + Clone + Send + Sync,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
> KernelsServicePort<Store>
    for KernelsService<
        C,
        I,
        Binder,
        SelectionPolicies<Planner, Select>,
        Uniqueness,
        Policies,
        Ops,
        Fns,
    >
{
    fn prepare_for_run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        let bound = <&BoundNode>::try_from((program, NodeAddress::from(node)))
            .map_err(|_missing| OperatorFault::NotRun)?;
        if let Some(fault) = &bound.fault {
            return Err(fault.clone());
        }
        let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
        self.prepare(program, node, &shapes, kind_words, symbols)
    }

    type Active<'a, D, P, R>
        = KernelLoanService<'a, I, Self, D, Store, P, R>
    where
        Self: 'a,
        Store: 'a,
        D: RunDriverServicePort<Store> + 'a,
        P: PlanInputsServicePort<Store> + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<Policies, Select, Uniqueness, C, I, Ops, Fns, Binder: BindingServicePort>
    BindingWordsServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Words = Binder::Words;
    fn literals(&self) -> &Self::Words {
        self.binder.literals()
    }
}

impl<Policies, Select, Uniqueness, C: CompareServicePort, I, Binder: BindingServicePort, Ops, Fns>
    KernelBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Comparison = C;
    type Resolver = Binder;
    fn select_resolver(&self) -> &Binder {
        &self.binder
    }
    fn comparison(&self) -> &C {
        &self.compare
    }
}

impl<Policies, Select, Uniqueness, C, I, Binder, Ops, Fns> ScalarBindingsServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Selection = Fns;
    fn selected_functions(&self) -> &Fns {
        &self.items
    }
}

impl<Policies, Select, Uniqueness, C: CompareServicePort, I, Binder, Ops, Fns>
    ExpressionBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.compare.bind(function, right)
    }
    fn evaluate_bound(
        &self,
        comparison: &BoundComparison,
        text: TextBytes<'_>,
    ) -> PredicateOutcome {
        self.compare.holds(comparison, text)
    }
}

impl<
    Policies,
    C,
    I: Instruments,
    Binder,
    Planner: SelectExecutionServicePort,
    Select: SelectionAccessServicePort,
    Uniqueness: SelectUniquenessServicePort,
    Ops,
    Fns: ScalarSelectionServicePort,
> SelectionCompilerServicePort
    for KernelsService<
        C,
        I,
        Binder,
        SelectionPolicies<Planner, Select>,
        Uniqueness,
        Policies,
        Ops,
        Fns,
    >
{
    fn build_selection(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        shapes: &[&Shape],
        condition: Scalar,
        values: Vec<Scalar>,
        admission: Option<Box<OperatorFault>>,
    ) -> Selection {
        let projection = BoundProjectionFacts {
            program,
            node,
            shapes,
            condition: &condition,
            values: &values,
        };
        let multiplicity = match self.uniqueness.select_multiplicity(projection.into()) {
            RowDelivery::All => Multiplicity::All,
            RowDelivery::Distinct => Multiplicity::Distinct,
        };
        let SelectionPolicies { planner, access } = &self.select;
        let candidates = planner.plan_candidates(&condition, shapes.len().into());
        let state = if admission.is_some() {
            PredicateAdmission::Deferred
        } else {
            PredicateAdmission::Admitted
        };
        let candidates = match access.build_selection((&candidates).into(), state) {
            AccessPath::Scan => Candidates::All,
            AccessPath::Probe => candidates,
        };
        Selection {
            admission,
            candidates,
            values,
            condition,
            multiplicity,
        }
    }
}

impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    PairedBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type PairKit =
        <<Policies::Scans as ScanBindingsServicePort>::Paired as PairedBindingServicePort>::PairKit;
    type Matcher =
        <<Policies::Scans as ScanBindingsServicePort>::Paired as PairedBindingServicePort>::Matcher;
    type Policy =
        <<Policies::Scans as ScanBindingsServicePort>::Paired as PairedBindingServicePort>::Policy;
    fn pair_policy(&self) -> &Self::Policy {
        self.policies.scans().paired_columns().pair_policy()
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
impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    OrderedSetsBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Outputs = <<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::Outputs;
    fn outputs(&self) -> &Self::Outputs {
        self.policies.scans().sets().outputs()
    }
    type Policy=<<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::Policy;
    fn set_policy(&self) -> &Self::Policy {
        self.policies.scans().sets().set_policy()
    }
    type Session<'scan,'frame,D,S,P,R>=<<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::Session<'scan,'frame,D,S,P,R>
    where
    Self: 'scan,
    'frame:'scan,
    D:'frame,
    S: Tables + 'frame,
    P: PlanInputsServicePort<S>+'frame,
    R: FileResourcesServicePort+'frame;
    type UnionSession<'scan,'frame,'table,D,S,P,R>=<<Policies::Scans as ScanBindingsServicePort>::Sets as OrderedSetsBindingServicePort>::UnionSession<'scan,'frame,'table,D,S,P,R>
    where
    Self:'scan,
    'frame:'scan,
    'table:'scan,
    D:'frame,
    S: Tables + 'frame + 'table,
    P: PlanInputsServicePort<S>+'frame,
    R: FileResourcesServicePort+'frame;
}
impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    SelectionWorkerServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Self: ObservationServicePort + EvaluationBindingServicePort,
{
    type Binding = <Policies::Scans as ScanBindingsServicePort>::Selection;
    fn selection(&self) -> &Self::Binding {
        self.policies.scans().selection()
    }
}

impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    OutputBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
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
impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    WorkerPoliciesServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Self: ObservationServicePort,
{
    type Scans = Policies::Scans;
    type Writers = Policies::Writers;
    type Policies = Policies;
    fn policies(&self) -> &Policies {
        &self.policies
    }
}

impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    ExecutionBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Self: ObservationServicePort
        + KernelPrepareServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
{
    fn execution<'scope, 'r, D, Store, P, R>(
        &'scope self,
        run: &'scope mut Evaluation<'r, D, Store, P, R>,
    ) -> impl KernelExecutionServicePort<'scope, 'r, Store = Store> + 'scope
    where
        Store: Tables + 'r,
        D: RunDriverServicePort<Store>,
        P: PlanInputsServicePort<Store>,
        R: FileResourcesServicePort,
    {
        self.operation_observer().measure_leaf(
            concat!(module_path!(), stringify!(::execution)).into(),
            || crate::kernels::concepts::kernel_execution::factory::new(self, run),
        )
    }
}

impl<Policies, Select, Uniqueness, C: EvaluationBindingServicePort, I, Binder, Ops, Fns>
    EvaluationBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn evaluation<'a, W>(&'a self) -> impl EvaluatorConstructorServicePort<'a, W>
    where
        W: ScalarWordsServicePort + 'a,
    {
        self.compare.evaluation()
    }
}

impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    GroupWorkerServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Groups =
        <<Policies::Scans as ScanBindingsServicePort>::Unary as GroupWorkerServicePort>::Groups;
    fn row_groups(&self) -> &Self::Groups {
        self.policies.scans().single_source().row_groups()
    }
}

/// Give the selected native worker exclusive access to a single dispatch.
pub(super) struct KernelLoanService<'a, I, K, D, S: Tables, P, R> {
    /// Observer chosen by the worker that bound this step.
    kit: &'a I,
    /// Selected execution and input policies.
    worker: &'a K,
    /// The driver, inputs and buffers stay borrowed through publication.
    frame: DispatchFrame<'a, D, S, P, R>,
}
impl<'a, I: Instruments, K, D, S: Tables, P, R> KernelLoanService<'a, I, K, D, S, P, R> {
    /// Bind the selected worker and its recorder for one execution.
    pub(super) const fn new(
        kit: &'a I,
        worker: &'a K,
        frame: DispatchFrame<'a, D, S, P, R>,
    ) -> Self {
        Self { kit, worker, frame }
    }
}
impl<'a, I: Instruments, K, D, S, P, R> ActiveKernelServicePort<'a, S>
    for KernelLoanService<'a, I, K, D, S, P, R>
where
    K: ExecutionBindingServicePort + ObservationServicePort,
    D: RunDriverServicePort<S>,
    S: Tables + 'a,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    fn kernel(self, step: &PreparedStep) -> KernelOutcome<S::Table> {
        let worker = self.worker;
        let loan = self.frame;
        let run = loan.run;
        let mut frame = Evaluation {
            driver: loan.driver,
            program: run.program,
            node: run.node,
            buffers: loan.buffers,
            inputs: loan.inputs,
            resources: loan.resources,
            excluded: run.excluded,
            frame_slots: run.frame_slots,
            primary_reader: loan.primary_reader,
            rows_in: run.rows_in,
            output: run.output,
        };
        crate::active_kernel::factory::new::<S, _, _>(self.kit, move |request| {
            let answer = worker.execution(&mut frame).execute(request);
            KernelOutcome {
                answer,
                rows_in: frame.rows_in,
                output: frame.output,
            }
        })
        .kernel(step)
    }
}

impl<'a, I: Instruments, K: ObservationServicePort<Kit = I>, D, S: Tables + 'a, P, R>
    From<(
        &'a K,
        &'a D,
        &'a mut P,
        &'a mut R,
        &'a mut FileBuffers<S>,
        Option<S::Reader<'a>>,
        KernelRun<'a, S>,
    )> for KernelLoanService<'a, I, K, D, S, P, R>
{
    fn from(
        (worker, driver, inputs, resources, buffers, primary_reader, run): (
            &'a K,
            &'a D,
            &'a mut P,
            &'a mut R,
            &'a mut FileBuffers<S>,
            Option<S::Reader<'a>>,
            KernelRun<'a, S>,
        ),
    ) -> Self {
        Self::new(
            worker.operation_observer(),
            worker,
            DispatchFrame {
                driver,
                inputs,
                resources,
                buffers,
                primary_reader,
                run,
            },
        )
    }
}

impl<Compare, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    TraversalBindingServicePort
    for KernelsService<Compare, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Ordered<'a, L, R, W>
        = OrderedLoanService<'a, Self::Pair<'a, L, R, W, 0>>
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + TableWriteServicePort + 'a;

    type Worklist = <Policies::Scans as ScanBindingsServicePort>::Worklist;
    fn worklist_policy(&self) -> &Self::Worklist {
        self.policies.scans().worklist()
    }
}
