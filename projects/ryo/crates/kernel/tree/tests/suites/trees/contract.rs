//! Factory clones preserve dependency selection without sharing mutable data.
use ryo_tree::{
    tree_events::interface::TreeEventsServicePort as _,
    tree_read::interface::TreeReadServicePort as _, trees::interface::TreesServicePort as _,
};
#[test]
fn file_publication_stays_local() {
    let workers = crate::trees(instrumentation::Off);
    let mut first = workers.empty();
    let second = workers.clone().empty();
    let sink = first.writer(2.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.leave_node(1.into());
    assert_eq!(sink.finished().element_count(), 1.into());
    assert_eq!(second.element_count(), 0.into());
}
