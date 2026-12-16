//! Verify kernel dispatch readiness checks reject unprepared worker buffers.
use super::interface::ExecuteServicePort;
use super::schema::{PullKind, PullRequest};
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::execute_binding::interface::ExecuteBindingServicePort as _;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort as _;
use crate::kernels::types::Evaluation;
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::prepare::types::BoundNode;
use crate::run::interface::RunServicePort as _;
use crate::run::types::NodeTable;
use crate::steps::types::NodeAddress;
use crate::test_tables::Store;
use crate::{run::types::FileBuffers, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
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
    let (driver, _) = work.worker.split_frame();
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
    let node = &work.plan.0.nodes[NodeAddress::from(work.node).0];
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
    {
        let mut execution = kernels.execution(&mut frame);
        check(&mut super::factory::new(&mut execution), node, &step);
    }
    assert!(matches!(frame.output, NodeTable::Absent));
    let snapshot = observer.snapshot().unwrap();
    let calls = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::execute::service::run_unary"];
    // Both the direct call and standard projection route through the measured unary path.
    assert_eq!(calls.calls, 2);
    assert_eq!(calls.outcomes["Failed"], 2);
}

fn check<'scope, 'frame>(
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
    let node = &work.plan.0.nodes[NodeAddress::from(work.node).0];
    let readers = Store::<false>::default();
    let left = work.input.tables[0].clone();
    let right = work.input.tables[1].clone();
    let primary = readers.read(&left);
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
