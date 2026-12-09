//! Types for binary64 bit patterns, stack formatting buffers, and decoded text lookups.

use super::constants::FLOAT_TEXT_CAPACITY;
use ryo_table::NameText;

/// Stack byte array backing `FloatBuffer`.
type FloatTextStorage = [u8; FLOAT_TEXT_CAPACITY];

/// Internal storage wrapped by `FloatBits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct FloatBitsStorage(pub u64);

/// Raw 64-bit IEEE-754 binary64 bit pattern decoded by a parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FloatBits(FloatBitsStorage);

/// Wraps `FloatBitsStorage` into `FloatBits` for `const` constructors in sibling `service.rs`.
pub(super) const fn wrap_float_bits(storage: FloatBitsStorage) -> FloatBits {
    FloatBits(storage)
}

impl From<u64> for FloatBits {
    #[inline]
    fn from(bits: u64) -> Self {
        Self(FloatBitsStorage(bits))
    }
}

impl From<FloatBits> for u64 {
    #[inline]
    fn from(bits: FloatBits) -> Self {
        bits.0.0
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

/// Internal stack storage wrapped by `FloatBuffer`.
#[derive(Clone, Copy, Debug)]
pub(super) struct FloatBufferStorage(pub FloatTextStorage);

/// Bounded stack buffer for formatting one canonical binary64 spelling without allocation.
#[derive(Clone, Copy, Debug)]
pub struct FloatBuffer(FloatBufferStorage);

impl Default for FloatBuffer {
    #[inline]
    fn default() -> Self {
        Self(FloatBufferStorage([0_u8; FLOAT_TEXT_CAPACITY]))
    }
}

impl AsMut<FloatBufferStorage> for FloatBuffer {
    #[inline]
    fn as_mut(&mut self) -> &mut FloatBufferStorage {
        &mut self.0
    }
}
