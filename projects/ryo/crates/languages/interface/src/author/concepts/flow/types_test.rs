//! Unit tests for flow ordinal conversions and ordering.

use super::types::{BlockNumber, EdgeOrdinal, StepOrdinal};

#[test]
fn flow_ordinals_round_trip_u32_and_little_endian_bytes() {
    let block = BlockNumber::from_le_bytes(42_u32.to_le_bytes());
    assert_eq!(u32::from(block), 42_u32, "BlockNumber round-trips u32");
    assert!(
        BlockNumber::from(0_u32) < block,
        "BlockNumber preserves numeric order"
    );

    let edge = EdgeOrdinal::from_le_bytes(7_u32.to_le_bytes());
    assert_eq!(u32::from(edge), 7_u32, "EdgeOrdinal round-trips u32");
    assert!(
        EdgeOrdinal::from(1_u32) < edge,
        "EdgeOrdinal preserves numeric order"
    );

    let step = StepOrdinal::from_le_bytes(99_u32.to_le_bytes());
    assert_eq!(u32::from(step), 99_u32, "StepOrdinal round-trips u32");
    assert!(
        StepOrdinal::from(10_u32) < step,
        "StepOrdinal preserves numeric order"
    );
}
