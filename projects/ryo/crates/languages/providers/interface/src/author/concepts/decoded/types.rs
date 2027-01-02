//! Passive binary64 bit-pattern wrapper shared across language providers.

/// Eight little-endian bytes encoding an IEEE-754 binary64 bit pattern.
type FloatRawBytes = [u8; 8];

/// Raw 64-bit IEEE-754 binary64 bit pattern decoded by a parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FloatBits(pub u64);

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

impl From<FloatRawBytes> for FloatBits {
    #[inline]
    fn from(bytes: FloatRawBytes) -> Self {
        Self(u64::from_le_bytes(bytes))
    }
}
