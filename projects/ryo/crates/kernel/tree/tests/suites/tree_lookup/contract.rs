//! Cached postings belong to one publication, even across worker reads.
use instrumentation::Off;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
#[test]
fn lookup_observes_the_current_publication() {
    let trees = crate::trees(Off);
    let mut tree = trees.empty();
    for start in [0, 2] {
        let writer = tree.writer(2.into());
        writer.enter_node(0.into(), 0.into(), start.into());
        writer.token(1.into(), 0.into(), start.into(), (start + 1).into());
        writer.leave_node((start + 1).into());
        let columns = writer.finished().as_ref();
        let reader = trees.lookup();
        assert_eq!(
            reader
                .starting_at(columns, start.into())
                .collect::<Vec<_>>(),
            [0.into(), 1.into()]
        );
        assert_eq!(reader.ending_at(columns, (start + 1).into()).count(), 2);
        assert_eq!(reader.starting_at(columns, (2 - start).into()).count(), 0);
    }
}
