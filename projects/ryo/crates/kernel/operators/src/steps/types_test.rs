//! Verify step, relation input, and plan node ordinal conversions.
use super::types::{NodeAddress, PlanNodeId, RelationInput, SourceOrdinal, StepNumber};

#[test]
fn round_trips_step_relation_and_node_ordinals() {
    assert_eq!(usize::from(SourceOrdinal::from(3)), 3);
    assert_eq!(usize::from(StepNumber::from(2)), 2);
    assert_eq!(u32::from(RelationInput::from(4)), 4);
    assert_eq!(u32::from(PlanNodeId::from(7)), 7);
    assert_eq!(NodeAddress::from(PlanNodeId::from(7)).0, 7);
    #[cfg(any(target_pointer_width = "32", target_pointer_width = "64"))]
    assert_eq!(NodeAddress::from(PlanNodeId::from(u32::MAX)).0, 0xffff_ffff);
}
