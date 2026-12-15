//! Exercise every direct public tree observation on one two-element tree.
use instrumentation::Off;
use ryo_table::table::types::{ByteSpan, Position};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::*;
use ryo_tree::trees::interface::TreesServicePort as _;

#[test]
fn tree_read_conforms() {
    let mut tree = crate::trees(Off).empty();
    let writer_state = tree.writer(3.into());
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.decoded_token(2.into(), 1.into(), 0.into(), 1.into(), "x".into());
    writer_state.set_syntax_acceptance(SyntaxAcceptance::Accepted);
    writer_state.leave_node(1.into());
    let read = writer_state.finished();
    let root = Position::from(0);
    let token = Position::from(1);
    assert_eq!(read.kind_of(root), 1.into());
    assert_eq!(read.field_of(token), 1.into());
    assert_eq!(read.ordinal_of(token), 0.into());
    assert_eq!(read.parent_of(token), root);
    assert_eq!(
        read.span_of(token),
        ByteSpan {
            start: 0.into(),
            end: 1.into()
        }
    );
    assert_eq!(read.children_of(root), [token]);
    assert_eq!(read.child_rows(root).collect::<Vec<_>>(), [token]);
    assert_eq!(read.attached_roots(), []);
    assert_eq!(
        (
            usize::from(read.element_count()),
            usize::from(read.node_count())
        ),
        (2, 1)
    );
    assert_eq!(read.subtree_end_of(root), token);
    assert_eq!(read.own_end(), 2.into());
    assert_eq!(read.ids_of_kind(2.into()), [token]);
    assert_eq!(read.ids_of_field(1.into()), [token]);
    assert_eq!(
        read.starting_at(0.into()).collect::<Vec<_>>(),
        [root, token]
    );
    assert_eq!(read.ending_at(1.into()).collect::<Vec<_>>(), [root, token]);
    assert_eq!(read.form_of(token), ElementForm::Token);
    assert_eq!(read.implied_of(root), Implied::No);
    assert_eq!(read.presence_of(2.into()), Presence::Present);
}
