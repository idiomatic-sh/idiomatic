//! Native node addresses preserve the full plan ID range on supported workers.
use super::schema::NodeAddress;
use super::types::PlanNodeId;

#[test]
fn addresses_match_node_positions_without_wrapping() {
    assert_eq!(NodeAddress::from(PlanNodeId::from(0)).0, 0);
    assert_eq!(NodeAddress::from(PlanNodeId::from(7)).0, 7);
    #[cfg(any(target_pointer_width = "32", target_pointer_width = "64"))]
    assert_eq!(NodeAddress::from(PlanNodeId::from(u32::MAX)).0, 0xffff_ffff);
}
