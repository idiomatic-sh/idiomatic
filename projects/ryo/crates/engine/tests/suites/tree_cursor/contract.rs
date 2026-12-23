//! Exercise the public traversal.
use crate::cursor_fixture::Bytes;
use crate::trace::Trace;
use crate::{cursor_fixture, recorder::PointLog};
use ryo_engine::tree_cursor::{
    concepts::file_visitor, factory, interface::TreeCursorServicePort as _, schema::WalkAction,
};
#[test]
fn public_contract() {
    let log = PointLog::default();
    assert_eq!(cursor_fixture::run(b"abc", log.clone()), Ok(3));
    assert_eq!(
        log.count_sum(
            "ryo_engine::tree_cursor::concepts::file_visitor::service",
            "nodes_visited"
        ),
        4
    );
    log.assert_all_balanced();
}
#[test]
fn ordered_traces() {
    for (action, expected) in [
        (
            WalkAction::Descend,
            vec![
                (0, 0, vec![]),
                (1, 1, vec![0]),
                (2, 2, vec![0, 1]),
                (3, 3, vec![0, 1, 2]),
                (4, 4, vec![0, 1]),
                (5, 5, vec![0]),
                (6, 6, vec![0, 5]),
            ],
        ),
        (
            WalkAction::SkipSubtree,
            vec![
                (0, 0, vec![]),
                (1, 1, vec![0]),
                (5, 2, vec![0]),
                (6, 3, vec![0, 5]),
            ],
        ),
    ] {
        let log = PointLog::default();
        let mut events = Vec::new();
        factory::new(
            Bytes,
            file_visitor::factory::new(Trace(action, &mut events), log.clone()),
            log.clone(),
        )
        .walk_file("nested".into(), &[0, 1, 2, 1, 0, 5])
        .expect("nested document");
        assert_eq!(events, expected);
        log.assert_all_balanced();
    }
}
