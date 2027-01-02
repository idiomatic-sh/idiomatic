//! Private helper value types for prefixed binary/octal/hex numeric literal decomposition.

use ryo_language::author::types::ByteSlice;

/// Bit width of one digit in a prefixed binary, octal, or hexadecimal literal.
#[derive(Clone, Copy, Debug)]
pub(super) struct DigitBitWidth(pub(super) u32);

/// Base prefix decomposition for a prefixed integer literal.
#[derive(Clone, Copy, Debug)]
pub(super) struct PrefixedDigits<'a> {
    /// Bit width per digit (1, 3, or 4).
    pub(super) width: DigitBitWidth,
    /// Digit bytes following the `0b`/`0o`/`0x` prefix.
    pub(super) digits: ByteSlice<'a>,
}
