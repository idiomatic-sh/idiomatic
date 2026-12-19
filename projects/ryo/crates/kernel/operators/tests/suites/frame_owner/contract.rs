//! Seed and reset behavior of the public frame factory.
use crate::operator_catalog;
use crate::tables::{Store, TestTable};
use instrumentation::{Off, recording::Recorder};
use ryo_operators::frame_owner::factory;
use ryo_operators::frame_owner::interface::FrameOwnerServicePort;
use ryo_operators::run::types::NodeTable;

#[test]
fn separate_owners_keep_their_seeds_and_publications_independent() {
    let kit = Recorder::default();
    check(
        factory::new(
            Store::default(),
            kit.clone(),
            ryo_operators::write_policy::factory::new,
        ),
        factory::new(
            Store::default(),
            Off,
            ryo_operators::write_policy::factory::new,
        ),
    );
    let snapshot = kit.snapshot().expect("frame publication completed");
    let event = &snapshot.threads[&std::thread::current().id()].points["operators.worker.frame"];
    assert_eq!(event.calls, 1);
    assert_eq!(event.counts["rows_in"], 2);
}

fn check(
    mut first: impl FrameOwnerServicePort<Store = Store>,
    mut second: impl FrameOwnerServicePort<Store = Store>,
) {
    let shape = operator_catalog::node_shape("n");
    let node = 0.into();
    first.seed(node, TestTable::from_rows(&shape, &[&[37], &[11]]));
    second.seed(node, TestTable::from_rows(&shape, &[&[5]]));
    let NodeTable::Materialized(other) = second.table(node) else {
        panic!("the second worker lost its request seed")
    };
    assert_eq!(other.rows_as_words(), [[5]]);
    first.ended();
    second.request_ended();
    assert!(matches!(second.table(node), NodeTable::Absent));
    let NodeTable::Materialized(table) = first.table(node) else {
        panic!("the first worker lost its request seed")
    };
    assert_eq!(table.rows_as_words(), [[37], [11]]);
    first.request_ended();
    assert!(matches!(first.table(node), NodeTable::Absent));
}
