//! Verify the scoped stop decision against a real prepared plan.
use super::interface::DecisionServicePort;
use super::service::DecisionService;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileRunServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::types::ProjectArguments;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::types::StopDeps;
use crate::prepare::types::{PlanInput, PreparedProgram};
use crate::prepare::types_test as prepared;
use crate::run::interface::RunServicePort;
use crate::run::service_test::Calls;
use crate::run::types::FileBuffers;
use crate::run::types::NodeTable;
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::stop_file::interface::StopFileServicePort;
use crate::stops::concepts::proof::interface::ProofServicePort;
use crate::stops::types::StopAnswer;
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker::{self, Work};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::interface::TreeReadServicePort;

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
            crate::builder::native_evaluation(&Off),
            crate::stops::concepts::sets::factory::new(Off),
            decisions.clone(),
        ),
        crate::builder::prefix(Off, &work.input.tree),
        &Off,
    );
    work.input.fail_next_fill = true;
    check_stop(
        &mut crate::file_loans::stop_file(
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
    check_stop(
        &mut crate::file_loans::stop_file(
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

fn check_stop(
    service: &mut impl StopFileServicePort,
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
        prepared::edit_graph(&mut work.plan).nodes[NodeAddress::from(work.node).0].stop_deps =
            StopDeps::One(missing);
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

#[test]
fn replacing_an_empty_producer_invalidates_the_decision_without_filling_inputs() {
    let decisions = Recorder::default();
    let probes = Recorder::default();
    check(&super::factory::new(
        crate::builder::native_evaluation(&Off),
        crate::stops::concepts::sets::factory::new(probes.clone()),
        decisions.clone(),
    ));
    let snapshot = decisions.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.stop.bind"].calls, 2);
    assert_eq!(points["operators.stop"].outcomes["Empty"], 1);
    assert_eq!(points["operators.stop"].outcomes["Proceed"], 2);
    let probe_snapshot = probes.snapshot().expect("all probe spans closed");
    assert!(
        probe_snapshot
            .threads
            .values()
            .all(|thread| thread.points.is_empty())
    );
}

fn check(policy: &(impl DecisionServicePort + ObservationServicePort<Kit = Recorder>)) {
    assert_eq!(policy.operation_observer(), &Calls("operators.stop", 0));
    let mut work = projected_base();
    work.input.fail_next_fill = true;
    let prefix = crate::builder::prefix(Off, &work.input.tree);
    let base = PlanNodeId::from(0);
    let shape = &work.plan.as_ref().nodes[0].shape;
    work.worker.seed(base, TestTable::from_rows(shape, &[]));
    {
        let mut file = borrow_file(
            policy,
            &prefix,
            work.worker.frame_mut(),
            &work.input,
            &mut work.context,
        );
        assert_eq!(file.stopped(&work.plan, work.node), StopAnswer::Empty);
        assert_eq!(file.stopped(&work.plan, 1.into()), StopAnswer::Proceed);
    }
    let scratch = &work.worker.frame().scratch;
    let epoch = scratch.known_epoch;
    let cached = &scratch.known[1];
    assert_eq!(cached.epoch, epoch);
    assert_eq!(cached.answer, StopAnswer::Proceed);
    work.worker
        .seed(base, TestTable::from_rows(shape, &[&[42]]));
    assert_ne!(work.worker.frame().scratch.known_epoch, epoch);
    let mut file = borrow_file(
        policy,
        &prefix,
        work.worker.frame_mut(),
        &work.input,
        &mut work.context,
    );
    assert_eq!(file.stopped(&work.plan, work.node), StopAnswer::Proceed);
    assert!(work.input.fail_next_fill);
    assert_eq!(policy.operation_observer(), &Calls("operators.stop", 3));
}

/// A projection depends on the first relation. The independent second base stays unfilled.
fn projected_base()
-> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>> {
    let shape = crate::test_dispatch::numeric_shape(1);
    let rows = TestTable::from_rows(&shape, &[&[42]]);
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["0".to_owned().into()],
    });
    test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (
                &OperatorCall::Base(0.into()),
                &[PlanInput::Relation(0.into())],
            ),
            (
                &OperatorCall::Base(1.into()),
                &[PlanInput::Relation(1.into())],
            ),
            (&project, &[PlanInput::Node(0.into())]),
        ],
        &[shape.clone(), shape],
        vec![rows.clone(), rows],
        Off,
    )
    .unwrap()
}

/// The public factory keeps the proof port private. Preserve the worker's
/// associated file type here so the internal cases can also query that port.
fn borrow_file<'a, W, Prefix, P, R>(
    owner: &'a W,
    prefix: &'a Prefix,
    buffers: &'a mut FileBuffers<Store>,
    inputs: &'a P,
    resources: &'a mut R,
) -> W::File<'a, Prefix, Store, P, R>
where
    W: DecisionServicePort,
    Prefix: PrefixServicePort,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    W::File::from((owner.decision_policy(), prefix, buffers, inputs, resources))
}

#[test]
fn recursive_proofs_for_a_stored_empty_producer_expire_after_replacement() {
    let mut work = projected_base();
    work.input.fail_next_fill = true;
    let owner = DecisionService::new(
        crate::builder::native_evaluation(&Off),
        crate::stops::concepts::sets::factory::new(Off),
        Off,
    );
    let prefix = crate::builder::prefix(Off, &work.input.tree);
    let shape = &work.plan.as_ref().nodes[0].shape;
    work.worker.seed(0.into(), TestTable::from_rows(shape, &[]));
    {
        let mut file = borrow_file(
            &owner,
            &prefix,
            work.worker.frame_mut(),
            &work.input,
            &mut work.context,
        );
        check_proofs(&mut file, &work.plan, work.node, work.input.file);
    }
    let scratch = &work.worker.frame().scratch;
    let cached = &scratch.known[NodeAddress::from(work.node).0];
    assert_eq!(cached.answer, StopAnswer::Empty);
    assert_eq!(cached.epoch, scratch.known_epoch);
    work.worker
        .seed(0.into(), TestTable::from_rows(shape, &[&[42]]));
    let mut file = borrow_file(
        &owner,
        &prefix,
        work.worker.frame_mut(),
        &work.input,
        &mut work.context,
    );
    assert_eq!(
        file.known(&work.plan, work.node, work.input.file),
        StopAnswer::Proceed
    );
    assert_eq!(file.stopped(&work.plan, work.node), StopAnswer::Proceed);
    assert!(work.input.fail_next_fill);
}

fn check_proofs(
    proof: &mut (impl ProofServicePort + StopFileServicePort),
    plan: &PreparedProgram,
    node: PlanNodeId,
    file: CellWord,
) {
    let bound = &plan.as_ref().nodes[NodeAddress::from(node).0];
    let independent = &plan.as_ref().nodes[1];
    assert_eq!(proof.stored_stop(0.into()), StopAnswer::Empty);
    assert_eq!(proof.stored_stop(1.into()), StopAnswer::Proceed);
    assert_eq!(proof.needs_stored(bound), StopAnswer::Empty);
    assert_eq!(proof.needs_stored(independent), StopAnswer::Proceed);
    assert_eq!(proof.needs_known(plan, bound, file), StopAnswer::Empty);
    assert_eq!(
        proof.needs_known(plan, independent, file),
        StopAnswer::Proceed
    );
    assert_eq!(proof.uncached(plan, bound, file), StopAnswer::Empty);
    assert_eq!(proof.uncached(plan, independent, file), StopAnswer::Proceed);
    assert_eq!(proof.known(plan, node, file), StopAnswer::Empty);
    assert_eq!(proof.known(plan, 1.into(), file), StopAnswer::Proceed);
    assert_eq!(proof.stopped(plan, node), StopAnswer::Empty);
    assert_eq!(proof.stopped(plan, 1.into()), StopAnswer::Proceed);
}
