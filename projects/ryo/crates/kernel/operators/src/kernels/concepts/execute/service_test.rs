//! Exercise standard dispatch, input demand and publication through the bound worker.
use super::interface::{ExecuteServicePort, ExecuteSessionServicePort};
use super::schema::PullRequest;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::kernels::types::Evaluation;
use crate::kernels::types_test;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{
    AxisArguments, OperatorCall, OperatorName, RenderSyntaxArguments,
};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, StepScope};
use crate::prepare::types_test as prepared;
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Calls;
use crate::run::types::TestFrame;
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::schema::NodeAddress;
use crate::test_tables::{Store, TestTable};
use crate::{run::types::FileBuffers, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cell::OnceCell;

fn standard<'a, 'p, 'r, 'frame, W, D, S, P, R>(
    worker: &'a W,
    frame: &'a mut Evaluation<'frame, D, S, P, R>,
    primary: Option<&'a S::Reader<'p>>,
    extras: [Option<S::Reader<'r>>; 3],
) -> <<W::Policies as StepPoliciesServicePort>::Standard as ExecuteServicePort>::Session<
    'a,
    'p,
    'r,
    'frame,
    W::Policies,
    D,
    S,
    P,
    R,
>
where
    'frame: 'a,
    'p: 'a,
    'r: 'a,
    W: WorkerPoliciesServicePort + 'a,
    D: 'frame,
    S: WorkerTablesServicePort + 'frame + 'p + 'r,
    P: PlanInputsServicePort<S> + 'frame,
    R: FileResourcesServicePort + 'frame,
{
    <<W::Policies as StepPoliciesServicePort>::Standard as ExecuteServicePort>::Session::from((
        worker.policies().standard_dispatch().step_policy(),
        worker.policies(),
        frame,
        primary,
        extras,
    ))
}

#[test]
fn check_step_ready_rejects_unprepared_worker_shape() {
    let mut work = test_operations::workload(OperatorName::Rows, 1, Off).expect("rows workload");
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let prepared_step = kernels
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .expect("prepare kernel step");
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let TestFrame { driver, .. } = work.worker.split_frame();
    let mut frame = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers: &mut buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    assert_eq!(
        standard(&kernels, &mut frame, None, [None; 3])
            .check_step_ready(&prepared_step)
            .err(),
        Some(OperatorFault::NotRun)
    );
}

#[test]
fn standard_dispatch_uses_the_bound_recorder_and_preserves_a_missing_primary() {
    let mut work = test_operations::workload(OperatorName::Project, 1, Off).unwrap();
    let observer = Recorder::default();
    let kernels =
        crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), observer.clone());
    let node = &work.plan.as_ref().nodes[NodeAddress::from(work.node).0];
    let shapes: Vec<_> = node.source_shapes.iter().collect();
    let step = kernels
        .prepare(
            &work.plan,
            work.node,
            &shapes,
            &[],
            &mut work.context.dictionary,
        )
        .unwrap();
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
    {
        let mut session = standard(&kernels, &mut frame, None, [None; 3]);
        check_missing_primary(&mut session, node, &step);
    }
    assert!(matches!(frame.output, NodeTable::Absent));
    let snapshot = observer.snapshot().unwrap();
    let calls = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::execute::service::run_unary"];
    // Both the direct call and standard projection route through the measured unary path.
    assert_eq!(calls.calls, 2);
    assert_eq!(calls.outcomes["Failed"], 2);
}

fn check_missing_primary<'frame>(
    service: &mut impl ExecuteSessionServicePort<'frame>,
    node: &BoundNode,
    step: &PreparedStep,
) {
    assert_eq!(
        service.next_pull(AxisPlan::Empty, node),
        Ok(PullRequest::Primary(0.into()))
    );
    assert_eq!(
        service.run_unary(node, step),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.run_standard(AxisPlan::Empty, node, step),
        Err(OperatorFault::MissingInput)
    );
}

#[test]
fn intersection_advances_from_primary_to_secondary_then_stops_pulling() {
    let mut work = test_operations::workload(OperatorName::Intersection, 2, Off).unwrap();
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let node = &work.plan.as_ref().nodes[NodeAddress::from(work.node).0];
    let readers = Store::<false>::default();
    let left = work.input.tables[0].clone();
    let right = work.input.tables[1].clone();
    let primary = readers.read(&left);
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
    let malformed = malformed_intersection();
    let mut extras = [None; 3];
    assert_eq!(
        standard(&kernels, &mut frame, None, extras).next_pull(AxisPlan::Empty, node),
        Ok(PullRequest::Primary(0.into()))
    );
    assert_eq!(
        standard(&kernels, &mut frame, Some(&primary), extras).next_pull(AxisPlan::Empty, node),
        Ok(PullRequest::Standard(1.into()))
    );
    extras[0] = Some(readers.read(&right));
    assert_eq!(
        standard(&kernels, &mut frame, Some(&primary), extras).next_pull(AxisPlan::Empty, node),
        Ok(PullRequest::Ready)
    );
    // A new loan starts without either reader. A failed lookup must not retain the previous pair.
    assert_eq!(
        standard(&kernels, &mut frame, None, [None; 3]).next_pull(AxisPlan::Empty, &malformed),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        standard(&kernels, &mut frame, None, [None; 3]).next_pull(AxisPlan::Empty, node),
        Ok(PullRequest::Primary(0.into()))
    );
}

#[test]
fn standard_execution_checks_requests_and_publishes_projection() {
    check(&super::factory::new(
        Off,
        crate::kernels::concepts::traversal::factory::new(Off),
    ));
}

fn check<E>(policy: &E)
where
    E: ExecuteServicePort,
{
    let physical = crate::run_factory::execution(Off, crate::kernel_fixture::symbols(Off));
    let mut work = test_operations::workload(OperatorName::Project, 3, Off).unwrap();
    let source = work.input.tables[0].clone();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = types_test::prepared_frame(&mut work, &slots);
    let node = &frame.program.as_ref().nodes[NodeAddress::from(frame.node).0];
    let step = node.binding.as_deref().unwrap();
    let axis = fixture(OperatorName::Axis);
    let empty = TestTable::from_rows(&axis.source_shapes[2], &[]);
    let single = TestTable::from_rows(&node.source_shapes[0], &[&source.rows_as_words()[0]]);
    let render = fixture(OperatorName::RenderSyntax);
    let wrong = render.binding.as_deref().unwrap();
    let render_args = rendering(&render);
    let axis_args = axis_plan(&axis);
    let malformed = malformed_intersection();
    let extras = [None; 3];
    let mut absent = E::Session::from((policy.step_policy(), &physical, &mut frame, None, extras));
    assert_eq!(
        absent.next_pull(AxisPlan::Empty, &malformed),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        absent.run_render(&render, render_args),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        absent.publish_axis(AxisPlan::Filled, &axis, axis_args),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        absent.run_unary(node, step),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        absent.run_standard(AxisPlan::Empty, node, step),
        Err(OperatorFault::MissingInput)
    );
    check_wrong_operation(&mut absent, &render, wrong);
    drop(absent);
    assert!(matches!(frame.output, NodeTable::Absent));
    let primary = source.reader();
    let mut filled = E::Session::from((
        policy.step_policy(),
        &physical,
        &mut frame,
        Some(&primary),
        [Some(empty.reader()), None, None],
    ));
    // Both readers are already open, so the pull planner need not resolve the missing ordinals.
    assert_eq!(
        filled.next_pull(AxisPlan::Empty, &malformed),
        Ok(PullRequest::Ready)
    );
    assert_eq!(
        filled.publish_axis(AxisPlan::Filled, &axis, axis_args),
        Ok(())
    );
    drop(filled);
    let mut complete = E::Session::from((
        policy.step_policy(),
        &physical,
        &mut frame,
        Some(&primary),
        extras,
    ));
    assert_eq!(
        complete.check_step_ready(step).map(|bound| bound.lifetime),
        Ok(StepScope::PerFile)
    );
    assert_eq!(
        complete.check_step_ready(wrong).map(|bound| bound.lifetime),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        complete.check_step_ready(step).map(|bound| bound.lifetime),
        Ok(StepScope::PerFile)
    );
    check_ready(&mut complete, node, step);
    assert_eq!(complete.run_render(&render, render_args), Ok(()));
    check_missing_inputs(&mut complete, &axis, &render);
    drop(complete);
    // A stale one-row publication must not satisfy the full projection check.
    let one = single.reader();
    let mut unary = E::Session::from((
        policy.step_policy(),
        &physical,
        &mut frame,
        Some(&one),
        extras,
    ));
    assert_eq!(unary.run_unary(node, step), Ok(()));
    drop(unary);
    let mut standard = E::Session::from((
        policy.step_policy(),
        &physical,
        &mut frame,
        Some(&primary),
        extras,
    ));
    assert_eq!(standard.run_standard(AxisPlan::Empty, node, step), Ok(()));
    drop(standard);
    check_projection(&frame.output);
}

fn check_projection(output: &NodeTable<TableHandle<TestTable>>) {
    let NodeTable::Materialized(TableHandle::Owned(table)) = output else {
        panic!("expected projected rows")
    };
    assert_eq!(table.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
}

#[test]
fn ordered_dispatch_uses_the_traversal_observer_instead_of_the_unary_observer() {
    let unary = Recorder::default();
    let walk = Recorder::default();
    let worker = super::factory::new(
        unary.clone(),
        crate::kernels::concepts::traversal::factory::new(walk.clone()),
    );
    check_walk(&worker);
    let ordered = "ryo_operators::kernels::concepts::traversal::service::ordered_dfs";
    assert_eq!(walk, Calls(ordered, 1));
    assert_eq!(unary, Calls(ordered, 0));
}

fn check_walk<E>(worker: &E)
where
    E: ExecuteServicePort,
{
    let physical = crate::run_factory::execution(Off, crate::kernel_fixture::symbols(Off));
    let mut work = test_operations::workload(OperatorName::OrderedDfs, 4, Off).unwrap();
    let tables = work.input.tables.clone();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = types_test::prepared_frame(&mut work, &slots);
    let node = &frame.program.as_ref().nodes[NodeAddress::from(frame.node).0];
    let step = node.binding.as_deref().unwrap();
    let roots = tables[0].reader();
    {
        let mut session = E::Session::from((
            worker.step_policy(),
            &physical,
            &mut frame,
            Some(&roots),
            [Some(tables[1].reader()), None, None],
        ));
        assert_eq!(
            session.next_pull(AxisPlan::Empty, node),
            Ok(PullRequest::Ready)
        );
        assert_eq!(session.run_standard(AxisPlan::Empty, node, step), Ok(()));
    }
    let NodeTable::Materialized(TableHandle::Owned(table)) = frame.output else {
        panic!("ordered traversal must publish")
    };
    let states = table
        .rows_as_words()
        .iter()
        .map(|row| *row.last().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(states, [0, 1, 0, 1]);
}

fn fixture(name: OperatorName) -> BoundNode {
    let mut work = test_operations::workload(name, 3, Off).unwrap();
    prepared::edit_graph(&mut work.plan)
        .nodes
        .remove(NodeAddress::from(work.node).0)
}

fn rendering(node: &BoundNode) -> &RenderSyntaxArguments {
    let OperatorCall::RenderSyntax(args) = &node.call else {
        panic!("expected render")
    };
    args
}

fn axis_plan(node: &BoundNode) -> &AxisArguments {
    let OperatorCall::Axis(args) = &node.call else {
        panic!("expected axis")
    };
    args
}

fn malformed_intersection() -> BoundNode {
    let mut malformed = fixture(OperatorName::Intersection);
    let OperatorCall::Intersection(set) = &mut malformed.call else {
        panic!("expected intersection")
    };
    set.written_inputs.0.clear();
    malformed
}

fn check_missing_inputs<'frame>(
    complete: &mut impl ExecuteSessionServicePort<'frame>,
    axis: &BoundNode,
    render: &BoundNode,
) {
    let rows = fixture(OperatorName::Rows);
    let render_args = rendering(render);
    let axis_args = axis_plan(axis);
    assert_eq!(
        complete.run_render(&rows, render_args),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        complete.publish_axis(AxisPlan::Filled, axis, axis_args),
        Err(OperatorFault::MissingInput)
    );
}

fn check_wrong_operation<'frame>(
    service: &mut impl ExecuteSessionServicePort<'frame>,
    render: &BoundNode,
    step: &PreparedStep,
) {
    assert_eq!(
        service.run_standard(AxisPlan::Empty, render, step),
        Err(OperatorFault::WrongOperation)
    );
}

fn check_ready<'frame>(
    service: &mut impl ExecuteSessionServicePort<'frame>,
    node: &BoundNode,
    step: &PreparedStep,
) {
    assert_eq!(
        service.next_pull(AxisPlan::Empty, node),
        Ok(PullRequest::Ready)
    );
    assert!(std::ptr::eq(service.check_step_ready(step).unwrap(), node));
}

#[test]
fn render_preserves_only_rows_with_a_spelling() {
    let mut work = test_operations::workload(OperatorName::RenderSyntax, 2, Off).unwrap();
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let source = work.input.tables[0].clone();
    let mut expected = source.rows_as_words().remove(1);
    let spelling = "rendered_name";
    let symbol = work
        .context
        .dictionaries
        .intern(&mut work.context.dictionary, spelling.as_bytes().into());
    expected.push(u64::from(u32::from(symbol)));
    assert_eq!(
        work.context
            .rendered
            .insert("expression".into(), vec![None, Some(spelling.into())],),
        None
    );
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = types_test::prepared_frame(&mut work, &slots);
    let node = &frame.program.as_ref().nodes[NodeAddress::from(frame.node).0];
    let OperatorCall::RenderSyntax(args) = &node.call else {
        panic!("expected render")
    };
    assert_eq!(
        standard(&kernels, &mut frame, Some(&source.reader()), [None; 3]).run_render(node, args),
        Ok(())
    );
    let NodeTable::Materialized(TableHandle::Owned(table)) = frame.output else {
        panic!("expected rendered row")
    };
    assert_eq!(table.rows_as_words(), [expected]);
}

#[test]
fn filled_axis_appends_each_child_in_source_order() {
    let mut work = test_operations::workload(OperatorName::Axis, 4, Off).unwrap();
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let tables = work.input.tables.clone();
    let starts = tables[0].rows_as_words();
    let expected = [0_usize, 2].map(|index| {
        let mut row = starts[index].clone();
        row.push(u64::try_from(index + 1).unwrap());
        row
    });
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = types_test::prepared_frame(&mut work, &slots);
    let node = &frame.program.as_ref().nodes[NodeAddress::from(frame.node).0];
    let OperatorCall::Axis(args) = &node.call else {
        panic!("expected axis")
    };
    assert_eq!(
        standard(
            &kernels,
            &mut frame,
            Some(&tables[0].reader()),
            [Some(tables[2].reader()), Some(tables[1].reader()), None],
        )
        .publish_axis(AxisPlan::Filled, node, args),
        Ok(())
    );
    let NodeTable::Materialized(TableHandle::Owned(table)) = frame.output else {
        panic!("expected child rows")
    };
    assert_eq!(table.rows_as_words(), expected);
}
