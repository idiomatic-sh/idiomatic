//! A seed invalidates cached answers and is owned until request end.
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::run::types::NodeTable;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;

#[test]
fn publication_invalidates_answers_and_outlives_only_the_file() {
    let mut frame = crate::frame_owner::factory::new(Store::<false>::default(), Off);
    let epoch = frame.view().0.scratch.known_epoch;
    let node = 0.into();
    let shape = test_dispatch::numeric_shape(1);
    frame.seed(node, TestTable::from_rows(&shape, &[&[34]]));
    assert_ne!(frame.view().0.scratch.known_epoch, epoch);
    frame.ended();
    let NodeTable::Materialized(table) = frame.table(node) else {
        panic!("the request seed was dropped with the file");
    };
    assert_eq!(table.rows_as_words(), [[34]]);
    frame.request_ended();
    assert!(matches!(frame.table(node), NodeTable::Absent));
}
