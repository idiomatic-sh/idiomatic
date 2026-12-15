//! Run the real dispatch boundary with a foreign prepared item and with one swapped operation.
use crate::{
    KernelPrepare, KernelRun, Kernels, NodeTable, OperatorCall, OperatorFault, OperatorName,
    PlanInputs, PlanNodeId, Prepare as _, PreparedProgram, PreparedStep, Resources, Run as _,
    RunService, Stops,
    test_tables::{Store, TestTable},
    test_worker,
};
use instrumentation::{Instruments, Off};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, CellWord, ShapeColumn},
};

fn unary() -> (Shape, OperatorCall, OperatorCall) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "item".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let project = OperatorCall::Project(crate::ProjectArguments {
        from: 0.into(),
        columns: vec!["item".to_owned().into()],
    });
    let antijoin = OperatorCall::Union(crate::UnionArguments {
        left: 0.into(),
        right: 0.into(),
        extra: Vec::new(),
    });
    (shape, project, antijoin)
}

#[test]
fn kernel_refuses_a_step_it_did_not_prepare() {
    let (shape, project, union) = unary();
    let sources = [crate::PlanInput::Relation(0.into())];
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
    let frame_slots = [const { std::cell::OnceCell::new() }; 2];
    let mut run = KernelRun::from(crate::kernels::types::Evaluation {
        driver: &work.driver,
        program: &work.plan,
        node: work.node,
        buffers: &mut work.worker,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &frame_slots,
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    });
    let kit = instrumentation::recording::Recorder::default();
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    assert_eq!(
        kernels.kernel(step, &mut run),
        Err(OperatorFault::WrongOperation)
    );
    for node in [u32::MAX, 0] {
        run.as_mut().node = node.into();
        assert_eq!(kernels.kernel(step, &mut run), Err(OperatorFault::NotRun));
    }
    let snapshot = kit.snapshot().expect("all refused dispatches closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
    let dispatch = &points["ryo_operators::kernels::service::kernel"];
    assert_eq!(dispatch.calls, 3);
    assert_eq!(dispatch.outcomes["Failed"], 3);
    assert!(matches!(run.as_ref().output, NodeTable::Absent));
}

#[derive(Clone)]
struct RefusingProject;
impl crate::OperatorShape<OperatorCall> for RefusingProject {
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        if inputs.is_empty() {
            return Err(OperatorFault::WrongBinding);
        }
        test_worker::kernels(ryo_symbols::factory::new(Off), Off).shape_of(call, inputs)
    }
}
impl crate::ScalarFamily for RefusingProject {
    type Selection = crate::FunctionItems;
}
impl KernelPrepare for RefusingProject {
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        test_worker::kernels(ryo_symbols::factory::new(Off), Off)
            .prepare(program, node, inputs, kind_words, symbols)
    }
}
impl Kernels<Store> for RefusingProject {
    fn kernel<N, T, M, P, R>(
        &self,
        step: &PreparedStep,
        _run: &mut KernelRun<'_, RunService<N, T, M>, Store, P, R>,
    ) -> Result<(), OperatorFault>
    where
        N: Kernels<Store>,
        T: Stops<Store>,
        M: Instruments,
        P: PlanInputs<Store>,
        R: Resources,
    {
        assert_eq!(step.as_ref().name, OperatorName::Project);
        Err(OperatorFault::WrongBinding)
    }
}

#[test]
fn swapped_shape_routes_only_the_selected_operator() {
    use crate::OperatorShape as _;
    let (_, project, union) = unary();
    let primary = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    assert!(!matches!(
        primary.shape_of(&project, &[]),
        Err(OperatorFault::WrongBinding)
    ));
    let normal_union = primary.shape_of(&union, &[]);
    assert!(!matches!(normal_union, Err(OperatorFault::WrongBinding)));
    let swapped = primary.with(OperatorName::Project, RefusingProject);
    assert!(matches!(
        swapped.shape_of(&project, &[]),
        Err(OperatorFault::WrongBinding)
    ));
    assert_eq!(swapped.shape_of(&union, &[]), normal_union);
}

#[test]
fn swapped_kernel_answers_its_operator() {
    use crate::prepare::service::{input, logical_program, node};
    let (shape, project, union) = unary();
    let external = crate::PlanInput::Relation(0.into());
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
    let mut logical = logical_program();
    input(&mut logical, external, shape);
    let one = [external];
    let two = [external, external];
    let independent = [(&project, &one[..]), (&union, &two[..])].map(|(call, sources)| {
        node(
            &mut logical,
            crate::LogicalNode {
                call,
                inputs: crate::PlanInputList(sources),
                scope: crate::StepScope::PerFile,
            },
        )
    });
    let swapped = test_worker::kernels(ryo_symbols::factory::new(Off), Off)
        .with(OperatorName::Project, RefusingProject);
    let swapped = crate::kernels::service::with(
        swapped,
        OperatorName::Rows,
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
    );
    let plan = crate::PrepareService::new(swapped.clone(), ryo_symbols::factory::new(Off), Off)
        .prepare(&logical, &[], work.context.symbols())
        .unwrap();
    let driver = RunService::new(
        swapped,
        crate::StopsService::new(
            crate::FunctionItems::all(),
            crate::builder::prefix(Off, &work.input.tree),
            Off,
        ),
        Off,
    );
    assert_eq!(
        driver.run(
            &plan,
            independent[0],
            &mut work.worker,
            &mut work.input,
            &mut work.context
        ),
        Err(OperatorFault::WrongBinding)
    );
    assert!(matches!(
        crate::run::service::table(&work.worker, independent[0]),
        NodeTable::Absent
    ));
    driver
        .run(
            &plan,
            independent[1],
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
        .unwrap();
    let NodeTable::Materialized(result) = crate::run::service::table(&work.worker, independent[1])
    else {
        panic!("ordinary union lost")
    };
    assert_eq!(result.rows_as_words(), [vec![41], vec![43]]);
}

mod derived;

/// Exercise the service itself so earlier shape checks in the frame cannot mask its errors.
#[test]
fn paired_services_reject_missing_shapes_and_unprepared_outputs() {
    use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
    use crate::kernels::concepts::traversal::interface::TraversalServicePort as _;
    use crate::run::concepts::writers::service::ensure_output_slot;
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
            let kit = instrumentation::recording::Recorder::default();
            let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
            let mut work = crate::test_operations::workload(kind, 4, Off).unwrap();
            let bound = work.plan.as_mut().nodes.last_mut().unwrap();
            assert_eq!(bound.source_shapes.len(), 2);
            bound.source_shapes.truncate(count);
            let expected = if count == 2 {
                OperatorFault::NotRun
            } else {
                let _slot = ensure_output_slot(
                    &mut work.worker.store,
                    &mut work.worker.scratch,
                    crate::run::types::WriterSlot::Output(work.node),
                    &bound.shape,
                );
                shape_fault.clone()
            };
            let left = work.input.tables[0].clone();
            let right = work.input.tables[1].clone();
            let node = crate::prepare::service::bound_node(&work.plan, work.node);
            let mut run = crate::kernels::types::Evaluation {
                driver: &work.driver,
                program: &work.plan,
                node: work.node,
                buffers: &mut work.worker,
                inputs: &mut work.input,
                resources: &mut work.context,
                excluded: None,
                frame_slots: &[const { std::cell::OnceCell::new() }; 2],
                primary_reader: None,
                rows_in: 0_u64.into(),
                output: NodeTable::Absent,
            };
            let result = if let OperatorCall::AsOf(args) = &node.call {
                kernels.as_of(&mut run, node, args, &left.reader(), &right.reader())
            } else {
                let OperatorCall::OrderedDfs(args) = &node.call else {
                    panic!("unexpected paired operation")
                };
                kernels.ordered_dfs(&mut run, node, args, &left.reader(), &right.reader())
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

fn check(
    service: impl super::concepts::kernel_execution::interface::KernelExecutionServicePort,
    step: &PreparedStep,
    expected: &Result<(), OperatorFault>,
) {
    assert_eq!(service.execute(step), *expected);
}

#[test]
fn rejected_frame_can_be_prepared_and_reused_for_ordered_output() {
    use super::concepts::execution_binding::interface::ExecutionBindingServicePort as _;
    use crate::run::concepts::writers::service::ensure_output_slot;
    use crate::run::types::{TableHandle, WriterSlot};
    let (shape, project, _) = unary();
    let input = TestTable::from_rows(&shape, &[&[43], &[41], &[43]]);
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &project,
        [crate::PlanInput::Relation(0.into())],
        std::slice::from_ref(&shape),
        vec![input],
        Off,
    )
    .unwrap();
    let step = work.plan.as_ref().nodes[0].binding.as_ref().unwrap();
    let mut frame = super::types::Evaluation {
        driver: &work.driver,
        program: &work.plan,
        node: work.node,
        buffers: &mut work.worker,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { std::cell::OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let kit = instrumentation::recording::Recorder::default();
    let worker = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    check(
        worker.execution(&mut frame),
        step,
        &Err(OperatorFault::NotRun),
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    let _slot = ensure_output_slot(
        &mut frame.buffers.store,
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
