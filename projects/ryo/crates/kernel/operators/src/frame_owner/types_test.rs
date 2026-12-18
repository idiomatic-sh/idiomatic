//! Frame loans and views observe the same file slots and request seeds.
use super::interface::FrameOwnerServicePort as _;
use super::types::FrameLoan;
use crate::prepare::types::StepScope;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::service_test as worker_tests;
use crate::run::types::{NodeTable, Publication};
use crate::run_factory;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;

#[test]
fn views_follow_file_shadowing_and_request_cleanup_through_loans() {
    let mut frame = super::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let node = 0.into();
    let seed = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[41], &[23]]);
    let driver = run_factory::evaluator(Off);
    frame.seed(node, seed);
    let mut loan = frame.lend();
    let nested = FrameLoan::from(&mut loan);
    worker_tests::publisher(&driver, nested.0).install(
        node,
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    assert!(matches!(
        NodeTable::from((&*loan.0, node)),
        NodeTable::Empty
    ));
    assert!(matches!(
        NodeTable::from((frame.view().0, node)),
        NodeTable::Empty
    ));
    frame.ended();
    let NodeTable::Materialized(table) = NodeTable::from((frame.view().0, node)) else {
        panic!("file cleanup must uncover the request seed")
    };
    assert_eq!(table.rows_as_words(), [[41], [23]]);
    frame.request_ended();
    assert!(matches!(
        NodeTable::from((frame.view().0, node)),
        NodeTable::Absent
    ));
}
