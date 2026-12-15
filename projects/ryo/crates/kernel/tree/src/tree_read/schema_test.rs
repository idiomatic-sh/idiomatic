//! Independent source positions that share an offset retain their insertion order.
use super::schema::Topology;
use crate::tree_events::interface::TreeEventsServicePort as _;
use crate::tree_read::interface::TreeReadServicePort as _;
use crate::trees::interface::TreesServicePort as _;
use instrumentation::Off;
use ryo_table::table::types::Position;

#[test]
fn equal_starts_keep_position_order_while_end_queries_use_the_other_column() {
    let mut tree = crate::tree_write::service_test::trees(Off).empty();
    let writer = tree.writer(2.into());
    writer.enter_node(1.into(), 0.into(), 2.into());
    writer.token(0.into(), 0.into(), 2.into(), 5.into());
    writer.leave_node(3.into());
    let _read = writer.finished();
    let topology: &Topology = &tree.as_ref().topology;
    assert!(topology.by_start.get().is_none());
    assert!(
        tree.starting_at(2.into())
            .eq([Position::from(0), Position::from(1)])
    );
    assert!(tree.ending_at(5.into()).eq([Position::from(1)]));
}
