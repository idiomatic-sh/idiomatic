//! Run the real dispatch boundary with one swapped operation.
use super::concepts::selection_worker::interface::SelectionWorkerServicePort;
use super::service::KernelsService;
use crate::active_kernel::interface::ActiveKernelSessionServicePort;
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::binding::schema::{BindingReply, SelectBindStep, SelectBinder};
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::kernel_prepare::types::{CompileScopeId, PreparedStep};
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::execute::interface::{
    ExecuteServicePort, ExecuteSessionServicePort as _,
};
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::kernel_projection::interface::{
    KernelProjectionServicePort, KernelProjectionSessionServicePort as _,
};
use crate::kernels::concepts::keyed::schema::{SelectProbe, SelectedKey};
use crate::kernels::concepts::ordered_sets_binding::interface::{
    OrderedAlignedSetsServicePort as _, OrderedSetsBindingServicePort,
};
use crate::kernels::concepts::recipe::interface::RecipeServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::kernels::concepts::traversal_binding::types::OrderedLoan;
use crate::kernels::concepts::traversal_binding::types::QueueLoan;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::KernelRun;
use crate::kernels::types::SelectionPolicies;
use crate::kernels::types::{Evaluation, KernelOutcome};
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::concepts::operator_bindings;
use crate::operator_catalog::concepts::ordered_dfs_kernel::interface::OrderedDfsKernelServicePort;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AsOfArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::ProjectArguments;
use crate::operator_catalog::types::UnionArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::BoundNode;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PlanInput;
use crate::prepare::types::PlanInputList;
use crate::prepare::types::PreparedProgram;
use crate::prepare::types::StepScope;
use crate::prepare::types::{FaultRisk, InputNumber, InputSet, LogicalNode, RowFailure};
use crate::prepare::types_test as prepared;
use crate::run::interface::RunServicePort as _;
use crate::run::types::TestFrame;
use crate::run::types::{FileBuffers, NodeTable};
use crate::run::types::{TableHandle, WriterSlot};
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::steps::types::PlanNodeId;
use crate::test_tables::{PORTS, PortCall, Store, TestReader, TestTable};
use crate::test_worker;
use crate::test_worker::Inputs;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cell::OnceCell;
use std::ops::Index;
use std::ptr;

/// Pair the recipe worker with a fresh dictionary from its own symbol service.
pub(crate) fn recipe_worker(
    kit: impl Instruments,
) -> (impl RecipeServicePort<OperatorCall>, Dictionary) {
    let dictionaries = crate::kernel_fixture::symbols(kit.clone());
    let symbols = dictionaries.layer(&FrozenDictionary::default());
    (
        crate::kernels::concepts::recipe_binding::service_test::worker(dictionaries, kit),
        symbols,
    )
}

/// Assemble a worker for unit checks of its private execution and binding operations.
pub(crate) fn worker<I, Words>(
    dictionaries: Words,
    kit: I,
) -> impl KernelsServicePort<Store, Selection: ScalarSelectionServicePort + Clone + Send + Sync>
+ KernelsServicePort<Store<true>>
+ OrderedSetsBindingServicePort
+ WorkerPoliciesServicePort<
    Policies: ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>,
> + SelectionWorkerServicePort<Kit = I>
where
    I: Instruments,
    Words: InternServicePort,
{
    KernelsService::new(
        kit.clone(),
        crate::kernels::concepts::recipe_binding::factory::new(
            &crate::operator_catalog::factory::new(
                operator_bindings::factory::new(kit.clone()),
                kit.clone(),
            ),
            crate::compare::factory::new(
                crate::run_factory::evaluation(
                    crate::scalar_selection::factory::new(kit.clone()),
                    &kit,
                ),
                kit.clone(),
            ),
            crate::compare::concepts::binding::factory::new(kit.clone(), dictionaries.clone()),
            kit.clone(),
            SelectionPolicies {
                planner: crate::operator_catalog::concepts::select_execution::factory::new(
                    kit.clone(),
                ),
                access: crate::kernels::concepts::selection_access::factory::new(kit.clone()),
            },
            crate::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
        ),
        crate::run_factory::execution(kit, dictionaries),
    )
}

pub(crate) fn unary() -> (Shape, OperatorCall, OperatorCall) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "item".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["item".to_owned().into()],
    });
    let antijoin = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 0.into(),
        extra: Vec::new(),
    });
    (shape, project, antijoin)
}

#[derive(Clone)]
struct ProjectOverride<K> {
    primary: K,
    outcome: ProjectOutcome,
}

#[derive(Clone, Copy)]
enum ProjectOutcome {
    Refuse,
    RefuseAfterWriting,
    RefuseAfterBorrowing,
    Publish,
}
impl<K: KernelsServicePort<Store>> OperatorShapeServicePort<OperatorCall> for ProjectOverride<K> {
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        if inputs.is_empty() {
            return Err(OperatorFault::WrongBinding);
        }
        self.primary.shape_of(call, inputs)
    }
}
impl<K: KernelsServicePort<Store>> KernelPrepareServicePort for ProjectOverride<K> {
    fn begin_compile_scope(&self) -> CompileScopeId {
        self.primary.begin_compile_scope()
    }

    fn end_compile_scope(&self, scope: CompileScopeId) {
        self.primary.end_compile_scope(scope);
    }

    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.primary
            .prepare(program, node, inputs, kind_words, symbols)
    }
}
impl<K: ScalarBindingsServicePort> ScalarBindingsServicePort for ProjectOverride<K> {
    type Selection = K::Selection;

    fn selected_functions(&self) -> &Self::Selection {
        self.primary.selected_functions()
    }
}

impl<K: KernelsServicePort<Store>> KernelsServicePort<Store> for ProjectOverride<K> {
    fn prepare_for_run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.primary
            .prepare_for_run(program, node, kind_words, symbols)
    }

    type Active<'a, D, P, R>
        = ProjectOutcome
    where
        Self: 'a,
        Store: 'a,
        D: RunDriverServicePort<Store> + 'a,
        P: PlanInputsServicePort<Store> + 'a,
        R: FileResourcesServicePort + 'a;
}
impl<'a, K, D, P, R>
    From<(
        &'a ProjectOverride<K>,
        &'a D,
        &'a mut P,
        &'a mut R,
        FrameLoan<&'a mut FileBuffers<Store>>,
        Option<TestReader<'a>>,
        KernelRun<'a, Store>,
    )> for ProjectOutcome
{
    fn from(
        (selected, _, _, _, _, _, _): (
            &'a ProjectOverride<K>,
            &'a D,
            &'a mut P,
            &'a mut R,
            FrameLoan<&'a mut FileBuffers<Store>>,
            Option<TestReader<'a>>,
            KernelRun<'a, Store>,
        ),
    ) -> Self {
        selected.outcome
    }
}
impl ActiveKernelSessionServicePort<'_, Store> for ProjectOutcome {
    fn kernel(self, step: &PreparedStep) -> KernelOutcome<TestTable> {
        assert_eq!(step.0.name, OperatorName::Project);
        match self {
            Self::Refuse => OperatorFault::WrongBinding.into(),
            Self::RefuseAfterWriting | Self::RefuseAfterBorrowing => {
                let (shape, _, _) = unary();
                let output = TestTable::from_rows(&shape, &[&[61]]);
                let handle = if matches!(self, Self::RefuseAfterWriting) {
                    TableHandle::Owned(output)
                } else {
                    TableHandle::Lent(output)
                };
                KernelOutcome {
                    answer: Err(OperatorFault::WrongBinding),
                    output: NodeTable::Materialized(handle),
                    rows_in: 1_u64.into(),
                }
            }
            Self::Publish => {
                let (shape, _, _) = unary();
                let output = TestTable::from_rows(&shape, &[&[61], &[67]]);
                (0_u64.into(), NodeTable::Materialized(output)).into()
            }
        }
    }
}

#[test]
fn swapped_shape_routes_only_the_selected_operator() {
    let (_, project, union) = unary();
    let primary = worker(crate::kernel_fixture::symbols(Off), Off);
    assert!(!matches!(
        primary.shape_of(&project, &[]),
        Err(OperatorFault::WrongBinding)
    ));
    let normal_union = primary.shape_of(&union, &[]);
    assert!(!matches!(normal_union, Err(OperatorFault::WrongBinding)));
    let swapped = crate::kernel_prepare::factory::new::<Store, _, _>(
        primary.clone(),
        OperatorName::Project,
        ProjectOverride {
            primary,
            outcome: ProjectOutcome::Refuse,
        },
        Off,
    );
    assert!(matches!(
        swapped.shape_of(&project, &[]),
        Err(OperatorFault::WrongBinding)
    ));
    assert_eq!(swapped.shape_of(&union, &[]), normal_union);
}

#[test]
fn swapped_kernel_answers_its_operator() {
    let (shape, project, union) = unary();
    let external = PlanInput::Relation(0.into());
    let table = TestTable::from_rows(&shape, &[&[41], &[43]]);
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &project,
        [external],
        std::slice::from_ref(&shape),
        vec![table],
        Off,
    )
    .unwrap();
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, external, shape);
    let one = [external];
    let two = [external, external];
    let independent = [(&project, &one[..]), (&union, &two[..])].map(|(call, sources)| {
        builder.node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(sources),
                scope: StepScope::PerFile,
            },
        )
    });
    let primary = worker(crate::kernel_fixture::symbols(Off), Off);
    let swapped = crate::kernel_prepare::factory::new::<Store, _, _>(
        primary.clone(),
        OperatorName::Project,
        ProjectOverride {
            primary: primary.clone(),
            outcome: ProjectOutcome::Refuse,
        },
        Off,
    );
    let swapped = crate::kernel_prepare::factory::new::<Store, _, _>(
        swapped,
        OperatorName::Rows,
        primary,
        Off,
    );
    let plan = crate::run_factory::planner(
        swapped.clone(),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&logical, &[], work.context.symbols())
    .unwrap();
    let functions = swapped.selected_functions().clone();
    let mut driver = crate::run::factory::new(
        crate::run_driver::factory::new(
            swapped,
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    crate::run_factory::evaluation(functions, &Off),
                    crate::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                crate::run_factory::prefix(Off, &work.input.tree),
                &Off,
            ),
            crate::run_factory::evaluator(Off),
            crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
            Off,
        ),
        crate::frame_owner::factory::new(
            Store::<false>::default(),
            Off,
            crate::write_policy::factory::new,
        ),
        crate::file_run::factory::new,
    );
    assert_eq!(
        driver.file()(&mut work.input, &mut work.context).run(&plan, independent[0]),
        Err(OperatorFault::WrongBinding)
    );
    assert!(matches!(driver.table(independent[0]), NodeTable::Absent));
    driver.file()(&mut work.input, &mut work.context)
        .run(&plan, independent[1])
        .unwrap();
    let NodeTable::Materialized(result) = driver.table(independent[1]) else {
        panic!("ordinary union lost")
    };
    assert_eq!(result.rows_as_words(), [vec![41], vec![43]]);
}

#[test]
fn refused_kernel_returns_only_its_owned_output_to_the_pool() {
    for (replacement, pooled) in [
        (ProjectOutcome::RefuseAfterBorrowing, 0),
        (ProjectOutcome::RefuseAfterWriting, 1),
    ] {
        let mut work = crate::test_operations::workload(OperatorName::Project, 3, Off).unwrap();
        let primary = worker(crate::kernel_fixture::symbols(Off), Off);
        let selected = crate::kernel_prepare::factory::new::<Store, _, _>(
            primary.clone(),
            OperatorName::Project,
            ProjectOverride {
                primary,
                outcome: replacement,
            },
            Off,
        );
        let functions = selected.selected_functions().clone();
        let mut driver = crate::run::factory::new(
            crate::run_driver::factory::new(
                selected,
                crate::stops::factory::new(
                    crate::stops::concepts::decision::factory::new(
                        crate::run_factory::evaluation(functions, &Off),
                        crate::stops::concepts::sets::factory::new(Off),
                        Off,
                    ),
                    crate::run_factory::prefix(Off, &work.input.tree),
                    &Off,
                ),
                crate::run_factory::evaluator(Off),
                crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
                Off,
            ),
            crate::frame_owner::factory::new(
                Store::<false>::default(),
                Off,
                crate::write_policy::factory::new,
            ),
            crate::file_run::factory::new,
        );
        assert_eq!(
            driver.file()(&mut work.input, &mut work.context).run(&work.plan, work.node),
            Err(OperatorFault::WrongBinding)
        );
        assert!(matches!(driver.table(work.node), NodeTable::Absent));
        assert_eq!(driver.as_ref().pooled_tables(), pooled);
    }
}

#[test]
fn replacement_can_publish_its_own_table_to_the_driver() {
    let (shape, project, _) = unary();
    let input = TestTable::from_rows(&shape, &[&[41]]);
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &project,
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![input],
        Off,
    )
    .unwrap();
    let primary = worker(crate::kernel_fixture::symbols(Off), Off);
    let selected = crate::kernel_prepare::factory::new::<Store, _, _>(
        primary.clone(),
        OperatorName::Project,
        ProjectOverride {
            primary,
            outcome: ProjectOutcome::Publish,
        },
        Off,
    );
    let functions = selected.selected_functions().clone();
    let mut driver = crate::run::factory::new(
        crate::run_driver::factory::new(
            selected,
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    crate::run_factory::evaluation(functions, &Off),
                    crate::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                crate::run_factory::prefix(Off, &work.input.tree),
                &Off,
            ),
            crate::run_factory::evaluator(Off),
            crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
            Off,
        ),
        crate::frame_owner::factory::new(
            Store::<false>::default(),
            Off,
            crate::write_policy::factory::new,
        ),
        crate::file_run::factory::new,
    );
    driver.file()(&mut work.input, &mut work.context)
        .run(&work.plan, work.node)
        .unwrap();
    let NodeTable::Materialized(result) = driver.table(work.node) else {
        panic!("replacement publication missing")
    };
    assert_eq!(result.rows_as_words(), [[61], [67]]);
    driver.ended();
}

mod derived;
mod literals;

/// Exercise the service itself so earlier shape checks in the frame cannot mask its errors.
#[test]
fn paired_services_reject_missing_shapes_and_unprepared_outputs() {
    for (kind, point, shape_fault) in [
        (
            OperatorName::OrderedDfs,
            "ryo_operators::kernels::concepts::traversal::service::ordered_dfs",
            OperatorFault::MissingInput,
        ),
        (
            OperatorName::AsOf,
            "ryo_operators::kernels::concepts::ordered_sets_binding::service::as_of",
            OperatorFault::ShapeMismatch,
        ),
    ] {
        for count in [0, 1, 2] {
            let kit = Recorder::default();
            let kernels = worker(crate::kernel_fixture::symbols(Off), kit.clone());
            let mut work = crate::test_operations::workload(kind, 4, Off).unwrap();
            let bound = prepared::edit_graph(&mut work.plan)
                .nodes
                .last_mut()
                .unwrap();
            assert_eq!(bound.source_shapes.len(), 2);
            bound.source_shapes.truncate(count);
            let TestFrame { driver, buffers } = work.worker.split_frame();
            let expected = if count == 2 {
                OperatorFault::NotRun
            } else {
                let _slot = crate::run::concepts::writers::service_test::prepare(
                    buffers,
                    WriterSlot::Output(work.node),
                    &bound.shape,
                );
                shape_fault.clone()
            };
            let left = work.input.tables[0].clone();
            let right = work.input.tables[1].clone();
            let node = Index::index(work.plan.as_ref(), work.node);
            let mut run = Evaluation {
                driver,
                program: &work.plan,
                node: work.node,
                buffers,
                inputs: &mut work.input,
                resources: &mut work.context,
                excluded: None,
                frame_slots: &[const { OnceCell::new() }; 2],
                primary_reader: None,
                rows_in: 0_u64.into(),
                output: NodeTable::Absent,
            };
            let result = if let OperatorCall::AsOf(args) = &node.call {
                run_as_of(
                    &kernels,
                    &mut run,
                    node,
                    args,
                    &left.reader(),
                    &right.reader(),
                )
            } else {
                let OperatorCall::OrderedDfs(_) = &node.call else {
                    panic!("unexpected paired operation")
                };
                run_standard(
                    &kernels,
                    &mut run,
                    Some(&left.reader()),
                    [Some(right.reader()), None, None],
                    AxisPlan::Empty,
                    node,
                    node.binding.as_deref().expect("prepared ordered walk"),
                )
            };
            assert_eq!(result, Err(expected));
            assert!(matches!(run.output, NodeTable::Absent));
            let snapshot = kit.snapshot().expect("failed service span closed");
            let points = &snapshot.threads[&std::thread::current().id()].points;
            assert_eq!(points.len(), 1);
            assert_eq!(points[point].calls, 1);
            assert_eq!(points[point].outcomes["Failed"], 1);
        }
    }
}

fn run_as_of<'a, W, D, S, P, R>(
    worker: &W,
    frame: &mut Evaluation<'_, D, S, P, R>,
    node: &BoundNode,
    args: &AsOfArguments,
    left: &S::Reader<'a>,
    right: &S::Reader<'a>,
) -> Result<(), OperatorFault>
where
    W: OrderedSetsBindingServicePort,
    S: WorkerTablesServicePort + 'a,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    W::AlignedSession::from((worker.set_policy(), (frame, left, right))).as_of(node, args)
}

fn run_standard<W, D, S, P, R>(
    worker: &W,
    frame: &mut Evaluation<'_, D, S, P, R>,
    primary: Option<&S::Reader<'_>>,
    extras: [Option<S::Reader<'_>>; 3],
    axis_plan: AxisPlan,
    node: &BoundNode,
    step: &PreparedStep,
) -> Result<(), OperatorFault>
where
    W: WorkerPoliciesServicePort,
    S: WorkerTablesServicePort,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    <<W::Policies as StepPoliciesServicePort>::Standard as ExecuteServicePort>::Session::from((
        worker.policies().standard_dispatch().step_policy(),
        worker.policies(),
        frame,
        primary,
        extras,
    ))
    .run_standard(axis_plan, node, step)
}

fn run_restricted_select<E, S>(
    execution: &mut E,
    probe: SelectProbe<'_, S>,
    readers: &[S::Reader<'_>],
    handles: &[OnceCell<S::Table>],
) -> Result<Option<S::Table>, OperatorFault>
where
    S: WorkerTablesServicePort,
    E: KernelProjectionServicePort<S>,
{
    match E::Session::from((execution.projection_policy(), readers))
        .finish_restricted_select(probe, handles)?
    {
        crate::kernels::concepts::execute::schema::RestrictedTable::Absent => Ok(None),
        crate::kernels::concepts::execute::schema::RestrictedTable::Present(table) => {
            Ok(Some(table))
        }
    }
}

fn check<'scope, 'frame>(
    service: impl KernelExecutionServicePort<'scope, 'frame>,
    step: &PreparedStep,
    expected: &Result<(), OperatorFault>,
) {
    assert_eq!(service.execute(step), *expected);
}

#[test]
fn rejected_frame_can_be_prepared_and_reused_for_ordered_output() {
    let (shape, project, _) = unary();
    let input = TestTable::from_rows(&shape, &[&[43], &[41], &[43]]);
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &project,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&shape),
        vec![input],
        Off,
    )
    .unwrap();
    let step = work.plan.as_ref().nodes[0].binding.as_ref().unwrap();
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut frame = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let kit = Recorder::default();
    let worker = worker(crate::kernel_fixture::symbols(Off), kit.clone());
    check(
        crate::kernels::concepts::kernel_execution::interface_test::open(&worker, &mut frame),
        step,
        &Err(OperatorFault::NotRun),
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    let _slot = crate::run::concepts::writers::service_test::prepare(
        frame.buffers,
        WriterSlot::Output(frame.node),
        &shape,
    );
    check(
        crate::kernels::concepts::kernel_execution::interface_test::open(&worker, &mut frame),
        step,
        &Ok(()),
    );
    let NodeTable::Materialized(TableHandle::Owned(result)) = frame.output else {
        panic!("the projection must own its prepared output")
    };
    // Project keeps the first occurrence of each tuple in encounter order.
    assert_eq!(result.rows_as_words(), [vec![43], vec![41]]);
    let snapshot = kit.snapshot().expect("both invocations closed");
    let dispatch = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::kernel_execution::service::execute"];
    assert_eq!(dispatch.calls, 2);
    assert_eq!(dispatch.outcomes["Failed"], 1);
    assert_eq!(dispatch.outcomes["Succeeded"], 1);
}
mod shape;

/// A replacement for one binding stage. No change to the catalog, dictionary, or planner.
#[derive(Clone)]
struct RejectSelect<W>(W);

impl<W: InternServicePort> BindingWordsServicePort for RejectSelect<W> {
    type Words = W;
    fn literals(&self) -> &W {
        &self.0
    }
}

impl<W: InternServicePort> BindingServicePort for RejectSelect<W> {
    fn bind_select_step(
        &self,
        binder: &mut SelectBinder<'_>,
        reply: BindingReply,
        shapes: &[&Shape],
        _symbols: &mut Dictionary,
    ) -> Result<SelectBindStep, OperatorFault> {
        assert!(matches!(reply, BindingReply::Start));
        assert_eq!(binder.as_ref().sources.len(), 1);
        assert_eq!(shapes.len(), 1);
        Err(OperatorFault::SourceNotText)
    }
}

/// Restore the enclosing thread-local trace on normal return or panic.
pub(crate) struct PriorTrace(pub(crate) Option<Vec<PortCall>>);

impl Drop for PriorTrace {
    fn drop(&mut self) {
        drop(PORTS.replace(self.0.take()));
    }
}

/// The probe has already selected an input key when a worker-local recipe is missing.
#[test]
fn restricted_select_recycles_its_gather_on_preparation_error() {
    let mut work = crate::test_operations::workload(OperatorName::Select, 3, Off).unwrap();
    prepared::edit_graph(&mut work.plan)
        .nodes
        .last_mut()
        .unwrap()
        .binding = None;
    let node = Index::index(work.plan.as_ref(), work.node);
    let OperatorCall::Select(arguments) = &node.call else {
        panic!("expected a select")
    };
    let words = crate::kernel_fixture::symbols(Off);
    let policies = crate::run_factory::execution(Off, words.clone());
    let owner = KernelsService::new(
        Off,
        crate::kernels::concepts::recipe_binding::factory::new(
            &crate::run_factory::operator_catalog(Off),
            crate::compare::factory::new(
                crate::run_factory::evaluation(crate::scalar_selection::factory::new(Off), &Off),
                Off,
            ),
            RejectSelect(words),
            Off,
            SelectionPolicies {
                planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
                access: crate::kernels::concepts::selection_access::factory::new(Off),
            },
            crate::kernels::concepts::select_uniqueness::factory::new(Off),
        ),
        policies,
    );
    let mut traced = crate::test_dispatch::traced(&work.worker, Off);
    let TestFrame { driver, buffers } = traced.split_frame();
    let source = work.input.tables[0].clone();
    let reader = buffers.store.read(&source);
    // Keys hold shared words. Only the gathered table needs a store release.
    let keys = buffers.store.each_key(
        &TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[1]]),
        0.into(),
    );
    let probe = SelectProbe {
        id: work.node,
        node,
        selection_key: SelectedKey {
            arguments,
            term: ProjectedColumn {
                source: 0.into(),
                column: 0.into(),
            },
        },
        keys,
    };
    let mut inputs = Inputs::<_, true>::from(work.input);
    let mut frame = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut inputs,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let _prior = PriorTrace(PORTS.replace(Some(Vec::new())));
    let (result, calls) = {
        let mut execution =
            super::concepts::kernel_execution::interface_test::open(&owner, &mut frame);
        let result = run_restricted_select(&mut execution, probe, &[reader], &[OnceCell::new()]);
        // The failed loan must still belong to the worker selected by the caller.
        assert!(ptr::eq(execution.worker(), &raw const owner));
        (result, PORTS.take().expect("traced gather"))
    };
    assert_eq!(result.unwrap_err(), OperatorFault::SourceNotText);
    assert!(matches!(frame.output, NodeTable::Absent));
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, PortCall::Column(_, _))),
        "no gathered columns: {calls:?}"
    );
    let recycled = calls
        .iter()
        .filter_map(|call| match call {
            PortCall::Release(id) => Some(*id),
            PortCall::Read(_) | PortCall::Cell(_) | PortCall::Column(..) | PortCall::Prepare => {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        recycled.len(),
        1,
        "expected one private gather release: {calls:?}"
    );
    assert_eq!(
        frame.buffers.store.pooled_addresses().collect::<Vec<_>>(),
        recycled
    );
}

#[test]
fn the_selected_binder_controls_preparation_before_a_recipe_is_cached() {
    let mut work = crate::test_operations::workload(OperatorName::Select, 3, Off).unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let external = PlanInput::Relation(0.into());
    let mut graph = LogicalProgram::default();
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    builder.input(&mut graph, external, bound.source_shapes[0].clone());
    let sources = [external];
    let node = builder.node(
        &mut graph,
        LogicalNode {
            call: &bound.call,
            inputs: PlanInputList(&sources),
            scope: StepScope::PerFile,
        },
    );
    let words = crate::kernel_fixture::symbols(Off);
    let selected = crate::compare::concepts::binding::factory::new(Off, words.clone());
    let seed = words.share(work.context.symbols());
    let normal = bind(&graph, selected, &mut words.seeded(&seed)).unwrap();
    let ordinary = Index::index(normal.as_ref(), node);
    assert_eq!(
        ordinary.binding.as_ref().map(|step| step.as_ref().0.name),
        Some(OperatorName::Select)
    );
    // A failed binding remains latent until this source actually contributes rows.
    let mut fresh = words.seeded(&seed);
    let deferred = bind(&graph, RejectSelect(words), &mut fresh).unwrap();
    let refused = Index::index(deferred.as_ref(), node);
    assert!(refused.binding.is_none());
    assert_eq!(
        refused.summary.fails,
        RowFailure::OnRows(InputSet(Box::new([InputNumber::from(0_usize)])))
    );
    assert_eq!(refused.profile.subgraph_may_fault, FaultRisk::MayFault);
}

fn bind(
    graph: &LogicalProgram<'_>,
    binder: impl BindingServicePort,
    symbols: &mut Dictionary,
) -> Result<PreparedProgram, OperatorFault> {
    let words = binder.literals().clone();
    let kernels = super::factory::new::<Store, _, _, _>(
        Off,
        crate::kernels::concepts::recipe_binding::factory::new(
            &crate::run_factory::operator_catalog(Off),
            crate::compare::factory::new(
                crate::run_factory::evaluation(crate::scalar_selection::factory::new(Off), &Off),
                Off,
            ),
            binder,
            Off,
            SelectionPolicies {
                planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
                access: crate::kernels::concepts::selection_access::factory::new(Off),
            },
            crate::kernels::concepts::select_uniqueness::factory::new(Off),
        ),
        crate::run_factory::execution(Off, words.clone()),
    );
    crate::run_factory::planner(
        kernels,
        words.clone(),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(words, Off),
        Off,
    )
    .prepare(graph, &[], symbols)
}

/// Bind the selected traversal to the same exclusive frontier as the real worker.
pub(crate) fn open_ordered<'a, B, C>(worker: &'a B, loan: OrderedLoan<'a, C>) -> B::Session<'a, C>
where
    B: OrderedDfsKernelServicePort,
    C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
{
    B::Session::from((worker, loan))
}

/// Open the chosen scan without requiring tests to name its private type.
pub(crate) fn selection<'a, B, P>(binding: &'a B, paths: P) -> B::Scan<'a, P>
where
    B: SelectionBindingServicePort,
    P: SelectionPathsServicePort + 'a,
{
    B::Scan::from((binding, paths))
}
/// Assemble the worker-selected loan exactly as the driver does.
pub(crate) fn open<'a, K, D, P, R>(
    worker: &'a K,
    driver: &'a D,
    inputs: &'a mut P,
    resources: &'a mut R,
    buffers: &'a mut FileBuffers<Store>,
    run: KernelRun<'a, Store>,
) -> K::Active<'a, D, P, R>
where
    K: KernelsServicePort<Store>,
    D: RunDriverServicePort<Store>,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    K::Active::from((
        worker,
        driver,
        inputs,
        resources,
        FrameLoan(&mut *buffers),
        None,
        run,
    ))
}
/// Borrow all three selected services for one physical dispatch.
pub(crate) fn open_worklist<'a, B, C, K>(
    worker: &'a B,
    loan: QueueLoan<'a, C, K>,
) -> B::Session<'a, C, K>
where
    B: WorklistKernelServicePort,
    C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
    K: TableColumnsServicePort,
{
    B::Session::from((worker.propagation_policy(), loan))
}

#[test]
fn successive_loans_on_one_frame_report_only_to_the_selected_worker() {
    let (shape, project, _) = unary();
    let input = TestTable::from_rows(&shape, &[&[43], &[41], &[43]]);
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &project,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&shape),
        vec![input],
        Off,
    )
    .unwrap();
    let step = work.plan.as_ref().nodes[0].binding.as_ref().unwrap();
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let slots = [const { OnceCell::new() }; 2];
    let run = || KernelRun {
        program: &work.plan,
        node: work.node,
        excluded: None,
        frame_slots: &slots,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let first = Recorder::default();
    let second = Recorder::default();
    let before = worker(crate::kernel_fixture::symbols(Off), first.clone());
    let after = worker(crate::kernel_fixture::symbols(Off), second.clone());
    let refused = open(
        &before,
        driver,
        &mut work.input,
        &mut work.context,
        buffers,
        run(),
    )
    .kernel(step);
    assert_eq!(refused.answer, Err(OperatorFault::NotRun));
    assert!(matches!(refused.output, NodeTable::Absent));
    let _slot = crate::run::concepts::writers::service_test::prepare(
        buffers,
        WriterSlot::Output(work.node),
        &shape,
    );
    let published = open(
        &after,
        driver,
        &mut work.input,
        &mut work.context,
        buffers,
        run(),
    )
    .kernel(step);
    assert_eq!(published.answer, Ok(()));
    assert_eq!(u64::from(published.rows_in), 3);
    let NodeTable::Materialized(TableHandle::Owned(result)) = published.output else {
        panic!("the second worker must publish its projection")
    };
    assert_eq!(result.rows_as_words(), [vec![43], vec![41]]);
    for (kit, outcome) in [(first, "Failed"), (second, "Succeeded")] {
        let snapshot = kit.snapshot().expect("loan closed");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        for path in [
            "ryo_operators::active_kernel::service::kernel",
            "ryo_operators::kernels::concepts::kernel_execution::service::execute",
        ] {
            assert_eq!(points[path].calls, 1);
            assert_eq!(points[path].outcomes[outcome], 1);
        }
    }
}
