//! Unit tests for `FloatBits` conversions.

use super::types::FloatBits;

#[test]
fn converts_float_bits_round_trip() {
    let raw = 3.5_f64.to_bits();
    let from_u64 = FloatBits::from(raw);
    let from_bytes = FloatBits::from(raw.to_le_bytes());
    assert_eq!(from_u64, from_bytes);
    assert_eq!(u64::from(from_u64), raw);
}
