//! Typed wrappers for compact binary wire encoding and fail-closed decoding.

/// Current recursion nesting depth for tree decoders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WireDepth(pub(crate) u8);

/// Single-byte discriminator tag on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireTag(pub(crate) u8);

/// Encoded single-byte unsigned integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireU8(pub(crate) u8);

/// Encoded 16-bit unsigned integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireU16(pub(crate) u16);

/// Encoded 32-bit unsigned integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireU32(pub(crate) u32);

/// Encoded 64-bit unsigned integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireU64(pub(crate) u64);

/// Encoded 64-bit signed integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireI64(pub(crate) i64);

/// Encoded 128-bit signed integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireI128(pub(crate) i128);

/// Encoded collection or byte-slice length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireLen(pub(crate) usize);

/// Decoded length and safe eager preallocation capacity for a wire vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireVecHeader {
    /// Total number of elements expected on the wire.
    pub(crate) count: WireLen,
    /// Capped preallocation capacity preventing allocation amplification on forged lengths.
    pub(crate) prealloc: WireLen,
}

/// Borrowed payload bytes. Decoding consumes the slice from the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireBytes<'a>(pub(crate) &'a [u8]);

/// Owned bytes of an encoded payload or a decoded byte string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WireOwnedBytes(pub(crate) Vec<u8>);

/// Borrowed UTF-8 string slice to write onto the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireStr<'a>(pub(crate) &'a str);

/// Owned UTF-8 string decoded from the wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WireString(pub(crate) String);
