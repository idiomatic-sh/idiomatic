//! Source positions preserve their four-byte little-endian encodings.
use super::service::{line_column_from_le_bytes, line_from_le_bytes};

#[test]
fn a_line_and_column_retain_their_entire_native_value() {
    assert_eq!(
        u32::from(line_from_le_bytes(u32::MAX.to_le_bytes())),
        u32::MAX
    );
    assert_eq!(
        u32::from(line_column_from_le_bytes(0x1020_3040_u32.to_le_bytes())),
        0x1020_3040
    );
}
