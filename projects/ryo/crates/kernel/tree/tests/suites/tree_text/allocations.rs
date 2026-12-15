//! Decoded text and node properties borrow the finished file arena.
use dhat::Profiler;
use instrumentation::Off;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::*;
use ryo_tree::tree_reports::interface::TreeReportsServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
#[test]
fn borrowed_text_requires_no_heap_blocks() {
    if !crate::isolated(concat!(
        module_path!(),
        "::borrowed_text_requires_no_heap_blocks"
    )) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    for n in [256_u32, 1024] {
        let mut file = crate::trees(Off).empty();
        let sink = file.writer(2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        sink.node_property(1.into(), "label".into());
        for i in 0..n {
            sink.decoded_token(1.into(), 0.into(), i.into(), (i + 1).into(), "é".into());
        }
        sink.leave_node(n.into());
        let read = sink.finished();
        let before = crate::blocks();
        let retained = crate::live_bytes();
        for i in 1..=n {
            assert_eq!(read.decoded_of(i.into()), TokenText::Decoded("é".into()));
            assert_eq!(
                read.property_of(0.into(), 1.into()),
                PropertyText::Recorded("label".into())
            );
        }
        assert_eq!(crate::blocks(), before);
        assert_eq!(crate::live_bytes(), retained);
    }
}
