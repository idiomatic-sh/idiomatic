//! Types for binary64 bit patterns, stack formatting buffers, and decoded text lookups.

use super::constants::FLOAT_TEXT_CAPACITY;
use ryo_table::NameText;

/// Eight little-endian bytes representing an IEEE-754 binary64 bit pattern.
type FloatRawBytes = [u8; 8];

/// Stack byte array backing `FloatBuffer`.
type FloatTextStorage = [u8; FLOAT_TEXT_CAPACITY];

/// Borrowed byte slice over a `FloatBuffer`'s stack storage.
type FloatTextSlice = [u8];

/// Raw 64-bit IEEE-754 binary64 bit pattern decoded by a parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FloatBits(u64);

impl FloatBits {
    /// Constructs `FloatBits` from eight little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded float bits drops the value"]
    pub const fn from_le_bytes(bytes: FloatRawBytes) -> Self {
        Self(u64::from_le_bytes(bytes))
    }
}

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
pub struct FloatBuffer(FloatTextStorage);

impl Default for FloatBuffer {
    #[inline]
    fn default() -> Self {
        Self([0_u8; FLOAT_TEXT_CAPACITY])
    }
}

impl FloatBuffer {
    /// Borrows the underlying stack byte slice mutably inside the concept.
    #[inline]
    pub(super) const fn as_mut_slice(&mut self) -> &mut FloatTextSlice {
        &mut self.0
    }
}
