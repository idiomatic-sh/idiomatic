//! Sparse explicit text is resolved after the segment's last node.
use crate::{
    FileTree, TokenText, TreeText as _, TreeWrite as _,
    tree_write::service::{finished, writer},
};

#[test]
fn only_decoded_tokens_receive_text_records_after_numbering() {
    let mut tree = FileTree::default();
    let mut sink = writer(&mut tree, 4.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.token(2.into(), 0.into(), 0.into(), 1.into());
    sink.decoded_token(3.into(), 0.into(), 1.into(), 2.into(), "two".into());
    sink.enter_node(1.into(), 0.into(), 2.into());
    sink.leave_node(2.into());
    super::schema::close_node(&mut sink, 2.into());
    let read = finished(&mut sink);
    assert_eq!(read.columns.decoded.ready.len(), 1);
    assert_eq!(read.decoded_of(2.into()), TokenText::AsWritten);
    assert_eq!(read.decoded_of(3.into()), TokenText::Decoded("two".into()));
}
