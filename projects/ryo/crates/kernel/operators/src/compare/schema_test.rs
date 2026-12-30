//! Unit tests proving `HitSpan` ordering contracts on `compare::schema`.

use super::schema::HitSpan;
use ryo_language::{ByteSpan, Offset};
use std::cmp::Ordering;

#[test]
fn hit_span_orders_file_only_before_byte_ranges() {
    let early = HitSpan::Range(ByteSpan {
        start: Offset(2_u32),
        end: Offset(5_u32),
    });
    let late = HitSpan::Range(ByteSpan {
        start: Offset(2_u32),
        end: Offset(9_u32),
    });
    assert_eq!(HitSpan::FileOnly.cmp(&HitSpan::FileOnly), Ordering::Equal);
    assert_eq!(HitSpan::FileOnly.cmp(&early), Ordering::Less);
    assert_eq!(early.cmp(&HitSpan::FileOnly), Ordering::Greater);
    assert_eq!(early.cmp(&late), Ordering::Less);
    assert_eq!(early.partial_cmp(&late), Some(Ordering::Less));
}
