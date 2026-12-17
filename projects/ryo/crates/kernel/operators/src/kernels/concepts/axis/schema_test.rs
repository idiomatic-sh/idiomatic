//! A new walk has no marks and begins with a live, nonzero epoch.
use super::schema::{VisitEpoch, VisitedIndex, VisitedMask, VisitedNodes};
use ryo_relations::cells::types::NodeId;

#[test]
fn fresh_walk_has_no_seen_nodes_or_reserved_slots() {
    let seen = VisitedNodes::default();
    assert!(seen.node_slots.is_empty());
    assert_eq!(seen.node_slots.capacity(), 0);
    assert_eq!(seen.visited_count.0, 0);
    assert!(seen.visit_epoch == VisitEpoch(1));
}

#[test]
fn a_smaller_visited_table_preserves_the_low_slot_bits() {
    for raw in [0_u64, 1, 42, u64::MAX] {
        let node = NodeId::from(raw);
        let small = VisitedIndex::from((node, VisitedMask(15)));
        let large = VisitedIndex::from((node, VisitedMask(63)));
        assert!(large.0 < 64);
        assert_eq!(small.0, large.0 & 15);
    }
}
