//! Unit tests for checked `NodeIndex` and `SourceOffset` schema conversions.

use super::errors::ParseError;
use super::schema::{
    GENTLE_GROWTH_DIVISOR, GENTLE_GROWTH_THRESHOLD, NO_NODE, NODE_INDEX_ROOT, NodeIndex,
    SOURCE_OFFSET_ZERO, SourceOffset,
};

#[test]
fn node_index_and_source_offset_round_trip_and_reject_overflow() {
    assert_eq!(NodeIndex::try_from(0_u32), Ok(NODE_INDEX_ROOT));
    assert_eq!(SourceOffset::from(0_u32), SOURCE_OFFSET_ZERO);
    assert!(GENTLE_GROWTH_THRESHOLD > GENTLE_GROWTH_DIVISOR);

    let index = NodeIndex::try_from(3_usize).expect("valid index");
    assert_eq!(u32::from(index), 3_u32);
    assert_eq!(usize::try_from(u32::from(index)), Ok(3_usize));
    assert_eq!(NodeIndex::try_from(3_u32), Ok(index));

    let sentinel = usize::try_from(NO_NODE).unwrap_or(usize::MAX);
    assert_eq!(
        NodeIndex::try_from(NO_NODE),
        Err(ParseError::NodeIndexOverflow { index: sentinel })
    );
    assert_eq!(
        NodeIndex::try_from(sentinel),
        Err(ParseError::NodeIndexOverflow { index: sentinel })
    );
    assert_eq!(
        NodeIndex::try_from(usize::MAX),
        Err(ParseError::NodeIndexOverflow { index: usize::MAX })
    );

    let offset = SourceOffset::try_from(12_usize).expect("valid offset");
    assert_eq!(u32::from(offset), 12_u32);
    assert_eq!(usize::try_from(u32::from(offset)), Ok(12_usize));
    if usize::BITS > 32_u32 {
        assert_eq!(
            SourceOffset::try_from(usize::MAX),
            Err(ParseError::SourceTooLarge {
                byte_len: usize::MAX
            })
        );
    }
}
