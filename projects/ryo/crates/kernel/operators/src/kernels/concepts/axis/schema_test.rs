//! A new walk has no marks and begins with a live, nonzero epoch.
use super::schema::{VisitEpoch, VisitedNodes};

#[test]
fn fresh_walk_has_no_seen_nodes_or_reserved_slots() {
    let seen = VisitedNodes::default();
    assert!(seen.node_slots.is_empty());
    assert_eq!(seen.node_slots.capacity(), 0);
    assert_eq!(seen.visited_count.0, 0);
    assert!(seen.visit_epoch == VisitEpoch(1));
}
