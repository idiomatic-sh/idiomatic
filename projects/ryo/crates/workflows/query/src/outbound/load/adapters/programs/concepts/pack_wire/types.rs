//! Typed wrappers for compact binary wire encoding and fail-closed decoding.

/// Byte offset cursor inside [`WireReader`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WireOffset(pub(crate) usize);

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

/// Borrowed byte slice to write onto the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireBytes<'a>(pub(crate) &'a [u8]);

/// Owned byte vector decoded from the wire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WireOwnedBytes(pub(crate) Vec<u8>);

/// Borrowed UTF-8 string slice to write onto the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireStr<'a>(pub(crate) &'a str);

/// Owned UTF-8 string decoded from the wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WireString(pub(crate) String);

/// Append-only binary buffer accumulating an encoded `.ryopack` payload.
#[derive(Clone, Debug, Default)]
pub(crate) struct WireWriter {
    /// Accumulated payload bytes.
    pub(crate) bytes: WireOwnedBytes,
}

/// Bounds-checked binary cursor decoding a `.ryopack` payload.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WireReader<'a> {
    /// Full payload slice.
    pub(crate) bytes: WireBytes<'a>,
    /// Current read cursor offset.
    pub(crate) pos: WireOffset,
}

/// Primitive wire operations and operator values shared by the three leaf codecs.
#[derive(Clone, Debug)]
pub(in crate::outbound::load) struct CodecPrimitives<W, O> {
    /// Binary representation and checked cursor operations.
    pub(in crate::outbound::load) wire: W,
    /// Primitive operator values in the same binary format.
    pub(in crate::outbound::load) operators: O,
}
