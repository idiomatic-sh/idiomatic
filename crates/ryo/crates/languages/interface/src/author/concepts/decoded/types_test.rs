//! Unit tests for `FloatBits`, `FloatBuffer`, and decoded capacity constants.

use super::constants::{FLOAT_TEXT_BYTES, WRITTEN_DIGITS_BYTES};
use super::types::{FloatBits, FloatBuffer};

#[test]
fn float_bits_round_trip_u64_and_bytes() {
    let raw = 1.5_f64.to_bits();
    let from_bytes = FloatBits::from_le_bytes(raw.to_le_bytes());
    let from_u64 = FloatBits::from(raw);
    assert_eq!(from_bytes, from_u64, "from_le_bytes matches From<u64>");
    assert_eq!(u64::from(from_bytes), raw, "From<FloatBits> recovers bits");
}

#[test]
fn float_buffer_and_constants_match_expected_sizes() {
    let mut buffer = FloatBuffer::default();
    assert_eq!(
        buffer.as_mut_slice().len(),
        usize::from(FLOAT_TEXT_BYTES),
        "FloatBuffer length equals FLOAT_TEXT_BYTES"
    );
    assert_eq!(
        usize::from(WRITTEN_DIGITS_BYTES),
        1026_usize,
        "WRITTEN_DIGITS_BYTES holds widest binary64 integer digits plus prefix"
    );
}
