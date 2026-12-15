//! Run the real dispatch boundary with a foreign prepared item and with one swapped operation.
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::active_kernel::interface::{
    ActiveKernelFactory, ActiveKernelServicePort,
};
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort as _;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort as _;
use crate::kernels::concepts::traversal::interface::TraversalServicePort as _;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::{Evaluation, KernelOutcome};
use crate::prepare::service as prepare;
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use crate::run::concepts::writers::interface::WriterStoreServicePort as _;
use crate::run::interface::FrameAccess as _;
use crate::run::interface::RunServicePort as _;
use crate::run::interface::WorkerFrameServicePort as _;
use crate::run::types::{TableHandle, WriterSlot};
use crate::test_tables::{Store, TestTable};
use crate::{
    FunctionItems, KernelRun, LogicalNode, NodeTable, OperatorCall, OperatorFault, OperatorName,
    OperatorShape, PlanInput, PlanInputList, PlanInputs, PlanNodeId, Prepare as _, PrepareService,
    PreparedProgram, PreparedStep, ProjectArguments, Resources, ScalarFamily, StepScope,
    StopsService, UnionArguments, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use std::cell::OnceCell;

fn unary() -> (Shape, OperatorCall, OperatorCall) {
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

#[test]
fn kernel_refuses_a_step_it_did_not_prepare() {
    let (shape, project, union) = unary();
    let sources = [PlanInput::Relation(0.into())];
    let both = [sources[0], sources[0]];
    let input = TestTable::from_rows(&shape, &[&[41]]);
    let mut work = test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&project, &sources), (&union, &both)],
        &[shape],
        vec![input],
        Off,
    )
    .unwrap();
    let step = work.plan.as_ref().nodes[0].binding.as_ref().unwrap();
    let frame_slots = [const { OnceCell::new() }; 2];
    let (driver, buffers) = work.worker.split_frame();
    let kit = Recorder::default();
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    for (node, expected) in [
        (work.node, OperatorFault::WrongOperation),
        (u32::MAX.into(), OperatorFault::NotRun),
        (0.into(), OperatorFault::NotRun),
    ] {
        let run = KernelRun {
            program: &work.plan,
            node,
            buffers,
            excluded: None,
            frame_slots: &frame_slots,
            primary_reader: None,
            rows_in: 0_u64.into(),
            output: NodeTable::Absent,
        };
        let refused =
            ActiveKernelFactory::new(&kernels, driver, &mut work.input, &mut work.context)
                .kernel(step, run);
        assert_eq!(refused.answer, Err(expected));
        assert!(matches!(refused.output, NodeTable::Absent));
    }
    let snapshot = kit.snapshot().expect("all refused dispatches closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 2);
    let active = &points["ryo_operators::kernels::concepts::active_kernel::service::kernel"];
    assert_eq!(active.calls, 3);
    assert_eq!(active.outcomes["Failed"], 3);
    let dispatch = &points["ryo_operators::kernels::service::kernel"];
    assert_eq!(dispatch.calls, 3);
    assert_eq!(dispatch.outcomes["Failed"], 3);
}

#[derive(Clone)]
enum ProjectOverride {
    Refuse,
    Publish,
}
impl OperatorShape<OperatorCall> for ProjectOverride {
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        if inputs.is_empty() {
            return Err(OperatorFault::WrongBinding);
        }
        test_worker::kernels(ryo_symbols::factory::new(Off), Off).shape_of(call, inputs)
    }
}
impl ScalarFamily for ProjectOverride {
    type Selection = FunctionItems;
}
impl KernelPrepareServicePort for ProjectOverride {
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        test_worker::kernels(ryo_symbols::factory::new(Off), Off)
            .prepare(program, node, inputs, kind_words, symbols)
    }
}
impl KernelsServicePort<Store> for ProjectOverride {}
impl ActiveKernelFactory<Store> for ProjectOverride {
    fn new<'a, D, P, R>(
        kernels: &'a Self,
        _driver: &'a D,
        _inputs: &'a mut P,
        _resources: &'a mut R,
    ) -> impl ActiveKernelServicePort<'a, Store> + 'a
    where
        D: RunDriverServicePort<Store>,
        P: PlanInputs<Store>,
        R: Resources,
        Store: 'a,
    {
        kernels.clone()
    }
}
impl<'a> ActiveKernelServicePort<'a, Store> for ProjectOverride {
    fn kernel(self, step: &PreparedStep, _run: KernelRun<'a, Store>) -> KernelOutcome<TestTable> {
        assert_eq!(step.as_ref().name, OperatorName::Project);
        match self {
            Self::Refuse => OperatorFault::WrongBinding.into(),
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
    let primary = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    assert!(!matches!(
        primary.shape_of(&project, &[]),
        Err(OperatorFault::WrongBinding)
    ));
    let normal_union = primary.shape_of(&union, &[]);
    assert!(!matches!(normal_union, Err(OperatorFault::WrongBinding)));
    let swapped = crate::kernel_prepare::factory::new::<Store, _, _>(
        primary,
        OperatorName::Project,
        ProjectOverride::Refuse,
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
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &project,
        [external],
        std::slice::from_ref(&shape),
        vec![table],
        Off,
    )
    .unwrap();
    let mut logical = prepare::logical_program();
    prepare::input(&mut logical, external, shape);
    let one = [external];
    let two = [external, external];
    let independent = [(&project, &one[..]), (&union, &two[..])].map(|(call, sources)| {
        prepare::node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(sources),
                scope: StepScope::PerFile,
            },
        )
    });
    let swapped = crate::kernel_prepare::factory::new::<Store, _, _>(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        OperatorName::Project,
        ProjectOverride::Refuse,
        Off,
    );
    let swapped = crate::kernel_prepare::factory::new::<Store, _, _>(
        swapped,
        OperatorName::Rows,
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        Off,
    );
    let plan = PrepareService::new(
        swapped.clone(),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        Off,
    )
    .prepare(&logical, &[], work.context.symbols())
    .unwrap();
    let mut driver = crate::run::factory::new(
        crate::run::concepts::run_driver::factory::new(
            swapped,
            StopsService::new(
                FunctionItems::all(),
                crate::builder::prefix(Off, &work.input.tree),
                Off,
            ),
            crate::run::concepts::evaluate::factory::new(Off),
            Off,
        ),
        Store::<false>::default(),
        Off,
    );
    assert_eq!(
        driver.run(&plan, independent[0], &mut work.input, &mut work.context),
        Err(OperatorFault::WrongBinding)
    );
    assert!(matches!(driver.table(independent[0]), NodeTable::Absent));
    driver
        .run(&plan, independent[1], &mut work.input, &mut work.context)
        .unwrap();
    let NodeTable::Materialized(result) = driver.table(independent[1]) else {
        panic!("ordinary union lost")
    };
    assert_eq!(result.rows_as_words(), [vec![41], vec![43]]);
}

#[test]
fn replacement_can_publish_its_own_table_to_the_driver() {
    let (shape, project, _) = unary();
    let input = TestTable::from_rows(&shape, &[&[41]]);
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &project,
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![input],
        Off,
    )
    .unwrap();
    let selected = crate::kernel_prepare::factory::new::<Store, _, _>(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        OperatorName::Project,
        ProjectOverride::Publish,
        Off,
    );
    let mut driver = crate::run::factory::new(
        crate::run::concepts::run_driver::factory::new(
            selected,
            StopsService::new(
                FunctionItems::all(),
                crate::builder::prefix(Off, &work.input.tree),
                Off,
            ),
            crate::run::concepts::evaluate::factory::new(Off),
            Off,
        ),
        Store::<false>::default(),
        Off,
    );
    driver
        .run(&work.plan, work.node, &mut work.input, &mut work.context)
        .unwrap();
    let NodeTable::Materialized(result) = driver.table(work.node) else {
        panic!("replacement publication missing")
    };
    assert_eq!(result.rows_as_words(), [[61], [67]]);
    driver.ended();
}

mod derived;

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
            "ryo_operators::kernels::concepts::ordered_sets::service::as_of",
            OperatorFault::ShapeMismatch,
        ),
    ] {
        for count in [0, 1, 2] {
            let kit = Recorder::default();
            let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
            let mut work = crate::test_operations::workload(kind, 4, Off).unwrap();
            let bound = work.plan.as_mut().nodes.last_mut().unwrap();
            assert_eq!(bound.source_shapes.len(), 2);
            bound.source_shapes.truncate(count);
            let (driver, buffers) = work.worker.split_frame();
            let expected = if count == 2 {
                OperatorFault::NotRun
            } else {
                let _slot = buffers.store.ensure_output_slot(
                    &mut buffers.scratch,
                    WriterSlot::Output(work.node),
                    &bound.shape,
                );
                shape_fault.clone()
            };
            let left = work.input.tables[0].clone();
            let right = work.input.tables[1].clone();
            let node = prepare::bound_node(&work.plan, work.node);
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
                kernels.execution(&mut run).ordered_sets().as_of(
                    node,
                    args,
                    &left.reader(),
                    &right.reader(),
                )
            } else {
                let OperatorCall::OrderedDfs(args) = &node.call else {
                    panic!("unexpected paired operation")
                };
                kernels
                    .execution(&mut run)
                    .ordered_dfs(node, args, &left.reader(), &right.reader())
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
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &project,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&shape),
        vec![input],
        Off,
    )
    .unwrap();
    let step = work.plan.as_ref().nodes[0].binding.as_ref().unwrap();
    let (driver, buffers) = work.worker.split_frame();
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
    let worker = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    check(
        worker.execution(&mut frame),
        step,
        &Err(OperatorFault::NotRun),
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    let _slot = frame.buffers.store.ensure_output_slot(
        &mut frame.buffers.scratch,
        WriterSlot::Output(frame.node),
        &shape,
    );
    check(worker.execution(&mut frame), step, &Ok(()));
    let NodeTable::Materialized(TableHandle::Owned(result)) = frame.output else {
        panic!("the projection must own its prepared output")
    };
    // Project keeps the first occurrence of each tuple in encounter order.
    assert_eq!(result.rows_as_words(), [vec![43], vec![41]]);
    let snapshot = kit.snapshot().expect("both invocations closed");
    let dispatch = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::service::kernel"];
    assert_eq!(dispatch.calls, 2);
    assert_eq!(dispatch.outcomes["Failed"], 1);
    assert_eq!(dispatch.outcomes["Succeeded"], 1);
}
