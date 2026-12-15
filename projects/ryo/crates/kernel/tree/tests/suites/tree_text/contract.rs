//! Borrow token and property text without reconstructing parser strings.

use instrumentation::Off;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::*;
use ryo_tree::tree_reports::interface::TreeReportsServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
#[test]
fn tree_text_conforms() {
    let mut tree = crate::trees(Off).empty();
    let writer_state = tree.writer(3.into());
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.decoded_token(2.into(), 0.into(), 0.into(), 1.into(), "x".into());
    writer_state.set_syntax_acceptance(SyntaxAcceptance::Accepted);
    writer_state.leave_node(1.into());
    let read = writer_state.finished();
    assert_eq!(read.decoded_of(0.into()), TokenText::AsWritten);
    assert_eq!(read.decoded_of(1.into()), TokenText::Decoded("x".into()));
    assert_eq!(
        read.property_of(0.into(), 1.into()),
        PropertyText::Unrecorded
    );
    assert_eq!(read.acceptance_of(), SyntaxAcceptance::Accepted);
    assert_eq!(usize::from(read.syntax_error_count()), 0);
    assert_eq!(read.diagnostics().count(), 0);
    assert_eq!(read.embedded_segments().count(), 0);
}
