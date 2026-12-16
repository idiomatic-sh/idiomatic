//! Frame loans and views observe the same file slots and request seeds.
use super::types::{FrameLoan, FrameView};
use crate::builder;
use crate::prepare::types::StepScope;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::service_test as worker_tests;
use crate::run::types::{FileBuffers, NodeTable, Publication};
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;

#[test]
fn views_follow_file_shadowing_and_request_cleanup_through_loans() {
    let mut frame = FileBuffers::from(Store::<false>::default());
    let node = 0.into();
    let seed = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[41], &[23]]);
    let driver = builder::evaluator(Off);
    let loan = FrameLoan::from(&mut frame);
    loan.0.seed(node, seed);
    worker_tests::publisher(&driver, loan.0).install(
        node,
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    assert!(matches!(
        FrameView::from(&frame).0.table(node),
        NodeTable::Empty
    ));
    FrameLoan::from(&mut frame).0.ended();
    let NodeTable::Materialized(table) = FrameView::from(&frame).0.table(node) else {
        panic!("file cleanup must uncover the request seed")
    };
    assert_eq!(table.rows_as_words(), [[41], [23]]);
    FrameLoan::from(&mut frame).0.request_ended();
    assert!(matches!(
        FrameView::from(&frame).0.table(node),
        NodeTable::Absent
    ));
}
