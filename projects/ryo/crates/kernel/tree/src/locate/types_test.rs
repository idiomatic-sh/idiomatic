//! Source positions preserve their four-byte little-endian encodings.

#[test]
fn a_line_and_column_retain_their_entire_native_value() {
    assert_eq!(u32::from(Line::from(u32::MAX)), u32::MAX);
    assert_eq!(u32::from(LineColumn::from(0x1020_3040_u32)), 0x1020_3040);
}

use crate::locate::types::*;
