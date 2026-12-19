//! Structured writes publish one posting per element in parser order.
use instrumentation::Off;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::*;
use ryo_tree::trees::interface::TreesServicePort as _;
#[test]
fn structured_postings_include_deferred_tokens_and_skip_absent_kinds() {
    let mut file = crate::trees(Off).empty();
    let sink = file.structured_writer(65.into(), &[KindSet::default()]);
    sink.enter_node(64.into(), 0.into(), 0.into());
    sink.token(64.into(), 0.into(), 0.into(), 1.into());
    sink.leave_node(1.into());
    let read = sink.finished();
    assert_eq!(read.ids_of_kind(64.into()), [0.into(), 1.into()]);
    assert_eq!(read.presence_of(63.into()), Presence::Absent);
    assert_eq!(read.kinds().collect::<Vec<_>>(), [KindBits::from(64)]);
}
