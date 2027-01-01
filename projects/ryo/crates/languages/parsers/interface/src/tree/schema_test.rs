//! Unit tests for checked `NodeIndex` and `SourceOffset` schema conversions.

use super::errors::ParseError;
use super::schema::{NO_NODE, NodeIndex, SourceOffset};
use super::types::{ByteOffset, NodeCount};

#[test]
fn node_index_and_source_offset_round_trip_and_reject_overflow() {
    let index = NodeIndex::try_from(3_usize).expect("valid index");
    assert_eq!(u32::from(index), 3_u32);
    assert_eq!(index.to_count(), Ok(NodeCount::from(3_usize)));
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
    assert_eq!(offset.to_byte_offset(), Ok(ByteOffset::from(12_usize)));
    if usize::BITS > 32_u32 {
        assert_eq!(
            SourceOffset::try_from(usize::MAX),
            Err(ParseError::SourceTooLarge {
                byte_len: usize::MAX
            })
        );
    }
}
