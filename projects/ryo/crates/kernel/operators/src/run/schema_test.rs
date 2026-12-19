//! File results shadow the request memo only while the file is open.
use super::types::{NodeTable, TableHandle};
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::inputs::schema::StorageTable;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::schema::ProgramNode;
use crate::run::service_test as worker_tests;
use crate::run::types::Publication;
use crate::steps::schema::NodeAddress;
use crate::test_operations;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{prepare::types::StepScope, test_dispatch};
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn file_empty_shadows_a_nonempty_constant_until_ended() {
    let mut worker = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let kit = Recorder::default();
    let driver = crate::run_factory::evaluator(kit.clone());
    let node = 4.into();
    let constant = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[7]]);
    assert!(matches!(
        StorageTable::from((&worker.view().0.scratch, node)).0,
        NodeTable::Absent
    ));
    worker_tests::publisher(&driver, worker.lend().0).install(
        node,
        Publication(NodeTable::Materialized(TableHandle::Owned(constant))),
        StepScope::CrossFile,
    );
    worker_tests::publisher(&driver, worker.lend().0).install(
        node,
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    assert!(matches!(
        StorageTable::from((&worker.view().0.scratch, node)).0,
        NodeTable::Empty
    ));
    worker_tests::publisher(&driver, worker.lend().0).install(
        node,
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    let snapshot = kit.snapshot().expect("both scopes closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::run::service::install"];
    assert_eq!(measured.calls, 3);
    assert_eq!(measured.outcomes["FirstWrite"], 2);
    assert_eq!(measured.outcomes["Overwritten"], 1);
    worker.ended();
    let NodeTable::Materialized(restored) = StorageTable::from((&worker.view().0.scratch, node)).0
    else {
        panic!("missing constant")
    };
    assert_eq!(restored.as_ref().rows_as_words(), [[7]]);
    worker.request_ended();
    assert!(matches!(
        StorageTable::from((&worker.view().0.scratch, node)).0,
        NodeTable::Absent
    ));
}

#[test]
fn checked_node_access_borrows_the_plan_and_rejects_unknown_addresses() {
    let work = test_operations::workload(OperatorName::Project, 3, Off).unwrap();
    let address = NodeAddress::from(work.node);
    let expected = &work.plan.as_ref().nodes[address.0];
    let bound = ProgramNode::try_from((&work.plan, address))
        .map(|node| node.0)
        .unwrap();
    assert!(std::ptr::eq(bound, expected));
    assert!(matches!(
        ProgramNode::try_from((&work.plan, NodeAddress(usize::MAX))).map(|node| node.0),
        Err(OperatorFault::MissingInput)
    ));
}
