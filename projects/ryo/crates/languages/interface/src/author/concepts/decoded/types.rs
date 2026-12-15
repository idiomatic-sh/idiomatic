//! Types for binary64 bit patterns, stack formatting buffers, and decoded text lookups.

use super::constants::FLOAT_TEXT_CAPACITY;
use ryo_table::table::types::NameText;

/// Stack byte array backing `FloatBuffer`.
type FloatTextStorage = [u8; FLOAT_TEXT_CAPACITY];

/// Raw 64-bit IEEE-754 binary64 bit pattern decoded by a parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FloatBits(pub(super) u64);

impl From<u64> for FloatBits {
    #[inline]
    fn from(bits: u64) -> Self {
        Self(bits)
    }
}

impl From<FloatBits> for u64 {
    #[inline]
    fn from(bits: FloatBits) -> Self {
        bits.0
    }
}

/// Outcome of reading a decoded token value or scalar node property from `Elements`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodedText<'e> {
    /// Recorded valid UTF-8 text borrowed from `Elements`.
    Text(NameText<'e>),
    /// No value was recorded for this element and property.
    Unrecorded,
    /// Bytes were recorded for this entry, but they are not valid UTF-8.
    NotUtf8,
}

/// Bounded stack buffer for formatting one canonical binary64 spelling without allocation.
#[derive(Clone, Copy, Debug)]
pub struct FloatBuffer(pub(super) FloatTextStorage);

impl Default for FloatBuffer {
    #[inline]
    fn default() -> Self {
        Self([0_u8; FLOAT_TEXT_CAPACITY])
    }
}
