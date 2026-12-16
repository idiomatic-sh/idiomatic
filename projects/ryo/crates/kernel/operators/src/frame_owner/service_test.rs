//! Observe the supplied frame across file and request boundaries.
use super::factory;
use super::interface::FrameOwnerServicePort as _;
use crate::run::types::NodeTable;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::recording::Recorder;

#[test]
fn frame_loans_observe_the_same_seed_until_request_end() {
    let kit = Recorder::default();
    let mut owner = factory::new(Store::<false>::default(), kit.clone());
    let shape = test_dispatch::numeric_shape(1);
    owner.seed(0.into(), TestTable::from_rows(&shape, &[&[37]]));
    owner.lend().0.ended();
    let NodeTable::Materialized(table) = owner.view().0.table(0.into()) else {
        panic!("the seed must survive file cleanup")
    };
    assert_eq!(table.rows_as_words(), [[37]]);
    owner.request_ended();
    assert!(matches!(owner.view().0.table(0.into()), NodeTable::Absent));
    let snapshot = kit.snapshot().expect("frame publication completed");
    let event = &snapshot.threads[&std::thread::current().id()].points["operators.worker.frame"];
    assert_eq!(event.calls, 1);
    assert_eq!(event.counts["rows_in"], 1);
}
