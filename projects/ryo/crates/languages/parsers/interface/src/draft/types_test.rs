//! Unit tests for `draft::types` layout bounds and `DraftLink` conversions.

use super::types::{ArenaDraftNode, DraftFlattenFrame, DraftLink, DraftSpanFrame};

#[test]
fn draft_records_preserve_compact_memory_layout() {
    assert_eq!(size_of::<ArenaDraftNode<u8, u8, ()>>(), 24_usize);
    assert_eq!(size_of::<ArenaDraftNode<u8, u8, u8>>(), 24_usize);
    assert_eq!(size_of::<DraftFlattenFrame>(), size_of::<[u32; 3]>());
    assert_eq!(size_of::<DraftSpanFrame>(), size_of::<[u32; 4]>());

    let link = DraftLink::from(7_u32);
    assert_eq!(u32::from(link), 7_u32);
}
