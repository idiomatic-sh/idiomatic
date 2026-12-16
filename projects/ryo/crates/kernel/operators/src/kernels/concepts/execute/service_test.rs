//! Exercise standard dispatch, input demand and publication through the bound worker.
use super::interface::ExecuteServicePort;
use super::schema::{PullKind, PullRequest};
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::execute_binding::interface::ExecuteBindingServicePort as _;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort as _;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::prepare::types::{BoundNode, StepScope};
use crate::prepare::types_test as prepared;
use crate::run::concepts::writer_store::interface::{
    WriterSessionServicePort as _, WriterStoreServicePort,
};
use crate::run::interface::RunServicePort;
use crate::run::types::TestFrame;
use crate::run::types::WriterSlot;
use crate::run::types::{NodeTable, TableHandle};
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::schema::NodeAddress;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::{Context, Inputs, Work};
use crate::{run::types::FileBuffers, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;

#[test]
fn check_step_ready_rejects_unprepared_worker_shape() {
    let mut work = test_operations::workload(OperatorName::Rows, 1, Off).expect("rows workload");
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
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
        kernels
            .execution(&mut frame)
            .standard()
            .check_step_ready(&prepared_step)
            .err(),
        Some(OperatorFault::NotRun)
    );
}

#[test]
fn standard_dispatch_uses_the_bound_recorder_and_preserves_a_missing_primary() {
    let mut work = test_operations::workload(OperatorName::Project, 1, Off).unwrap();
    let observer = Recorder::default();
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), observer.clone());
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
        let mut execution = kernels.execution(&mut frame);
        check_missing_primary(&mut super::factory::new(&mut execution), node, &step);
    }
    assert!(matches!(frame.output, NodeTable::Absent));
    let snapshot = observer.snapshot().unwrap();
    let calls = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::execute::service::run_unary"];
    // Both the direct call and standard projection route through the measured unary path.
    assert_eq!(calls.calls, 2);
    assert_eq!(calls.outcomes["Failed"], 2);
}

fn check_missing_primary<'scope, 'frame>(
    service: &mut impl ExecuteServicePort<'scope, 'frame, Store>,
    node: &BoundNode,
    step: &PreparedStep,
) {
    let extras = [None, None, None];
    assert_eq!(
        service.next_pull(AxisPlan::Empty, node, None, &extras),
        Ok(Some(PullRequest {
            ordinal: 0.into(),
            kind: PullKind::Primary
        }))
    );
    assert_eq!(
        service.run_unary(node, step, None),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.run_standard(AxisPlan::Empty, node, step, None, extras),
        Err(OperatorFault::MissingInput)
    );
}

#[test]
fn intersection_advances_from_primary_to_secondary_then_stops_pulling() {
    let mut work = test_operations::workload(OperatorName::Intersection, 2, Off).unwrap();
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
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
    let mut execution = kernels.execution(&mut frame);
    let mut extras = [None, None, None];
    assert_eq!(
        execution
            .standard()
            .next_pull(AxisPlan::Empty, node, None, &extras),
        Ok(Some(PullRequest {
            ordinal: 0.into(),
            kind: PullKind::Primary
        }))
    );
    assert_eq!(
        execution
            .standard()
            .next_pull(AxisPlan::Empty, node, Some(&primary), &extras),
        Ok(Some(PullRequest {
            ordinal: 1.into(),
            kind: PullKind::Standard
        }))
    );
    extras[0] = Some(readers.read(&right));
    assert_eq!(
        execution
            .standard()
            .next_pull(AxisPlan::Empty, node, Some(&primary), &extras),
        Ok(None)
    );
}

#[test]
fn standard_execution_checks_requests_and_publishes_projection() {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off).unwrap();
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let source = work.input.tables[0].clone();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = prepared_frame(&mut work, &slots);
    let node = &frame.program.as_ref().nodes[NodeAddress::from(frame.node).0];
    let step = node.binding.as_deref().unwrap();
    let mut execution = kernels.execution(&mut frame);
    check(
        &mut super::factory::new(&mut execution),
        node,
        step,
        &source,
    );
    drop(execution);
    let NodeTable::Materialized(TableHandle::Owned(table)) = frame.output else {
        panic!("expected projected rows")
    };
    assert_eq!(table.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
}

fn fixture(name: OperatorName) -> BoundNode {
    let mut work = test_operations::workload(name, 3, Off).unwrap();
    prepared::edit_graph(&mut work.plan)
        .nodes
        .remove(NodeAddress::from(work.node).0)
}

fn check<'scope, 'frame>(
    service: &mut impl ExecuteServicePort<'scope, 'frame, Store>,
    node: &BoundNode,
    step: &PreparedStep,
    table: &TestTable,
) {
    let render = fixture(OperatorName::RenderSyntax);
    let axis = fixture(OperatorName::Axis);
    let rows = fixture(OperatorName::Rows);
    let wrong = render.binding.as_deref().unwrap();
    assert_eq!(
        service.check_step_ready(step).map(|bound| bound.lifetime),
        Ok(StepScope::PerFile)
    );
    assert_eq!(
        service.check_step_ready(wrong).map(|bound| bound.lifetime),
        Err(OperatorFault::WrongOperation)
    );
    assert!(std::ptr::eq(service.check_step_ready(step).unwrap(), node));

    let mut malformed = fixture(OperatorName::Intersection);
    let OperatorCall::Intersection(set) = &mut malformed.call else {
        panic!("expected intersection")
    };
    set.written_inputs.0.clear();
    let extras = [None, None, None];
    let source = table.reader();
    assert_eq!(
        service.next_pull(AxisPlan::Empty, node, Some(&source), &extras),
        Ok(None)
    );
    assert_eq!(
        service.next_pull(AxisPlan::Empty, &malformed, None, &extras),
        Err(OperatorFault::MissingInput)
    );

    // Neither an unrenderable node nor an empty domain emits a row.
    let OperatorCall::RenderSyntax(render_args) = &render.call else {
        panic!("expected render")
    };
    assert_eq!(service.run_render(&render, render_args, &source), Ok(()));
    assert_eq!(
        service.run_render(&rows, render_args, &source),
        Err(OperatorFault::MissingInput)
    );
    let OperatorCall::Axis(axis_args) = &axis.call else {
        panic!("expected axis")
    };
    let empty = TestTable::from_rows(&axis.source_shapes[2], &[]);
    assert_eq!(
        service.publish_axis(
            AxisPlan::Filled,
            &axis,
            axis_args,
            &source,
            Some(empty.reader()),
            None
        ),
        Ok(())
    );
    assert_eq!(
        service.publish_axis(AxisPlan::Filled, &axis, axis_args, &source, None, None),
        Err(OperatorFault::MissingInput)
    );

    assert_eq!(
        service.run_unary(node, step, None),
        Err(OperatorFault::MissingInput)
    );
    // A stale unary publication must not satisfy the standard dispatch check.
    let single = TestTable::from_rows(&node.source_shapes[0], &[&table.rows_as_words()[0]]);
    assert_eq!(
        service.run_unary(node, step, Some(&single.reader())),
        Ok(())
    );
    assert_eq!(
        service.run_standard(AxisPlan::Empty, &render, wrong, None, extras),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        service.run_standard(
            AxisPlan::Empty,
            node,
            step,
            Some(&source),
            [None, None, None]
        ),
        Ok(())
    );
}

fn prepared_frame<'a, T, W>(
    work: &'a mut Work<T, W, impl RunServicePort<Store>>,
    slots: &'a [OnceCell<TestTable>; 2],
) -> Evaluation<'a, impl RunDriverServicePort<Store> + 'a, Store, Inputs<T>, Context<W>>
where
    T: TreeReadServicePort,
    W: InternServicePort,
{
    let node = &work.plan.as_ref().nodes[NodeAddress::from(work.node).0];
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let _slot = <Store as WriterStoreServicePort>::Session::from((
        &mut buffers.store,
        &mut buffers.scratch,
    ))
    .ensure_output_slot(WriterSlot::Output(work.node), &node.shape);
    Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: slots,
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    }
}

#[test]
fn render_preserves_only_rows_with_a_spelling() {
    let mut work = test_operations::workload(OperatorName::RenderSyntax, 2, Off).unwrap();
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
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
    let mut frame = prepared_frame(&mut work, &slots);
    let node = &frame.program.as_ref().nodes[NodeAddress::from(frame.node).0];
    let OperatorCall::RenderSyntax(args) = &node.call else {
        panic!("expected render")
    };
    assert_eq!(
        kernels
            .execution(&mut frame)
            .standard()
            .run_render(node, args, &source.reader()),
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
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let tables = work.input.tables.clone();
    let starts = tables[0].rows_as_words();
    let expected = [0_usize, 2].map(|index| {
        let mut row = starts[index].clone();
        row.push(u64::try_from(index + 1).unwrap());
        row
    });
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = prepared_frame(&mut work, &slots);
    let node = &frame.program.as_ref().nodes[NodeAddress::from(frame.node).0];
    let OperatorCall::Axis(args) = &node.call else {
        panic!("expected axis")
    };
    assert_eq!(
        kernels.execution(&mut frame).standard().publish_axis(
            AxisPlan::Filled,
            node,
            args,
            &tables[0].reader(),
            Some(tables[2].reader()),
            Some(tables[1].reader())
        ),
        Ok(())
    );
    let NodeTable::Materialized(TableHandle::Owned(table)) = frame.output else {
        panic!("expected child rows")
    };
    assert_eq!(table.rows_as_words(), expected);
}
