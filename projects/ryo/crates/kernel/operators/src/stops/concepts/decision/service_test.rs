//! Verify the scoped stop decision against a real prepared plan.
use crate::compare::types::FunctionItems;
use crate::file_run::interface::FileRunServicePort as _;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::prepare::types::StopDeps;
use crate::prepare::types::{PlanInput, PreparedProgram};
use crate::run::interface::RunServicePort as _;
use crate::run::types::NodeTable;
use crate::steps::types::{NodeAddress, PlanNodeId};
use crate::stop_file::factory as decision;
use crate::stops::concepts::decision::interface::DecisionServicePort;
use crate::stops::types::StopAnswer;
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn unfilled_base_needs_execution_but_an_empty_result_stops_immediately() {
    let shape = crate::test_dispatch::numeric_shape(1);
    let rows = TestTable::from_rows(&shape, &[]);
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &OperatorCall::Base(0.into()),
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![rows],
        Off,
    )
    .unwrap();
    let decisions = Recorder::default();
    let policy = crate::stops::factory::new(
        crate::stops::concepts::decision::factory::new(
            crate::builder::evaluation(FunctionItems, &Off),
            crate::stops::concepts::sets::factory::new(Off),
            decisions.clone(),
        ),
        crate::builder::prefix(Off, &work.input.tree),
        &Off,
    );
    work.input.fail_next_fill = true;
    check(
        &mut decision::new(
            &policy,
            work.worker.frame_mut(),
            &work.input,
            &mut work.context,
        ),
        &work.plan,
        work.node,
        StopAnswer::Proceed,
    );
    assert!(work.input.fail_next_fill);
    work.input.fail_next_fill = false;
    assert!(matches!(
        test_worker::execute(&mut work).unwrap(),
        NodeTable::Empty
    ));
    check(
        &mut decision::new(
            &policy,
            work.worker.frame_mut(),
            &work.input,
            &mut work.context,
        ),
        &work.plan,
        work.node,
        StopAnswer::Empty,
    );
    // Only the decision policy received this observer. Reopening the file borrow
    // must retain it even after the demand publishes an empty table.
    let snapshot = decisions.snapshot().expect("both stop checks closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.stop.bind"].calls, 2);
    assert_eq!(points["operators.stop"].calls, 2);
    assert_eq!(points["operators.stop"].outcomes["Proceed"], 1);
    assert_eq!(points["operators.stop"].outcomes["Empty"], 1);
}

fn check(
    service: &mut impl DecisionServicePort,
    plan: &PreparedProgram,
    node: PlanNodeId,
    expected: StopAnswer,
) {
    assert_eq!(service.stopped(plan, node), expected);
}

#[test]
fn unknown_node_cannot_prove_an_empty_result() {
    check_unknown(false);
}

#[test]
fn unknown_producer_cannot_prove_an_empty_result() {
    check_unknown(true);
}

fn check_unknown(upstream: bool) {
    let mut work = crate::test_operations::workload(OperatorName::Base, 1, Off).unwrap();
    let missing = PlanNodeId::from(u32::MAX);
    let node = if upstream {
        work.plan.0.nodes[NodeAddress::from(work.node).0].stop_deps = StopDeps::One(missing);
        work.node
    } else {
        missing
    };
    work.input.fail_next_fill = true;
    {
        let mut file =
            crate::file_run::factory::new(&mut work.worker, &mut work.input, &mut work.context);
        assert_eq!(file.stopped(&work.plan, node), StopAnswer::Proceed);
    }
    assert!(work.input.fail_next_fill);
}
