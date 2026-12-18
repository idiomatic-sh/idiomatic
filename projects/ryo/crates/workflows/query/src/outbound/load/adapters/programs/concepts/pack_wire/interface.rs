//! Contract for fail-closed binary wire encoding and decoding primitives.

use super::types::{
    WireBytes, WireDepth, WireI64, WireI128, WireLen, WireOwnedBytes, WireStr, WireString, WireTag,
    WireU8, WireU16, WireU32, WireU64, WireVecHeader,
};
use crate::outbound::load::adapters::programs::types::PackDecodeFault;
use instrumentation::Instruments;

/// Compact fail-closed binary wire primitives for `.ryopack` payload serialization.
pub(crate) trait PackWireServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Increment recursive decode depth, rejecting inputs deeper than the nesting limit.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] when depth exceeds the wire recursion limit.
    fn descend_depth(&self, depth: WireDepth) -> Result<WireDepth, PackDecodeFault>;

    /// Start a binary payload with its length-prefixed byte pool.
    /// The method name preserves the recorded `writer_with_bytes` replay point.
    fn writer_with_bytes(&self, pool: WireBytes<'_>) -> WireOwnedBytes;

    /// Verify that decoding consumed the complete payload.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] if unconsumed trailing bytes remain.
    fn check_exhausted(&self, unread: WireBytes<'_>) -> Result<(), PackDecodeFault>;

    /// Write a single tag byte.
    fn write_tag(&self, encoded: &mut WireOwnedBytes, tag: WireTag);

    /// Read a single tag byte.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] when `unread` is empty.
    fn read_tag(&self, unread: &mut WireBytes<'_>) -> Result<WireTag, PackDecodeFault>;

    /// Write an unsigned 8-bit integer.
    fn write_u8(&self, encoded: &mut WireOwnedBytes, value: WireU8);

    /// Read an unsigned 8-bit integer.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] when `unread` is empty.
    fn read_u8(&self, unread: &mut WireBytes<'_>) -> Result<WireU8, PackDecodeFault>;

    /// Write an unsigned 64-bit integer as LEB128 varint.
    fn write_u64(&self, encoded: &mut WireOwnedBytes, value: WireU64);

    /// Read an unsigned 64-bit LEB128 varint, rejecting overlong, non-canonical, or overflowing encodings.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on truncated, non-canonical, or overflowing input.
    fn read_u64(&self, unread: &mut WireBytes<'_>) -> Result<WireU64, PackDecodeFault>;

    /// Write a fixed 8-byte little-endian `u64` (ideal for hashes, bit patterns, and words).
    fn write_u64_fixed(&self, encoded: &mut WireOwnedBytes, value: WireU64);

    /// Read a fixed 8-byte little-endian `u64`.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] when fewer than 8 bytes remain.
    fn read_u64_fixed(&self, unread: &mut WireBytes<'_>) -> Result<WireU64, PackDecodeFault>;

    /// Write an unsigned 16-bit integer as LEB128 varint.
    fn write_u16(&self, encoded: &mut WireOwnedBytes, value: WireU16);

    /// Read an unsigned 16-bit LEB128 varint.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on truncated or overflowing input.
    fn read_u16(&self, unread: &mut WireBytes<'_>) -> Result<WireU16, PackDecodeFault>;

    /// Write an unsigned 32-bit integer as LEB128 varint.
    fn write_u32(&self, encoded: &mut WireOwnedBytes, value: WireU32);

    /// Read an unsigned 32-bit LEB128 varint.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on truncated or overflowing input.
    fn read_u32(&self, unread: &mut WireBytes<'_>) -> Result<WireU32, PackDecodeFault>;

    /// Write a signed 64-bit integer using zigzag + LEB128 varint.
    fn write_i64(&self, encoded: &mut WireOwnedBytes, value: WireI64);

    /// Read a zigzag + LEB128 signed 64-bit integer.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on truncated or invalid input.
    fn read_i64(&self, unread: &mut WireBytes<'_>) -> Result<WireI64, PackDecodeFault>;

    /// Write a signed 128-bit integer in fixed 16-byte little-endian format.
    fn write_i128(&self, encoded: &mut WireOwnedBytes, value: WireI128);

    /// Read a fixed 16-byte little-endian `i128`.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] when fewer than 16 bytes remain.
    fn read_i128(&self, unread: &mut WireBytes<'_>) -> Result<WireI128, PackDecodeFault>;

    /// Write a `usize` collection or slice length as a varint.
    fn write_len(&self, encoded: &mut WireOwnedBytes, len: WireLen);

    /// Read a length bounded by the remaining unread bytes so corrupt payloads can never OOM.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] when length exceeds remaining bytes.
    fn read_len(&self, unread: &mut WireBytes<'_>) -> Result<WireLen, PackDecodeFault>;

    /// Read a collection length paired with a capped eager preallocation capacity.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] when length exceeds remaining bytes.
    fn read_vec_header(&self, unread: &mut WireBytes<'_>)
    -> Result<WireVecHeader, PackDecodeFault>;

    /// Write a length-prefixed byte slice.
    fn write_bytes(&self, encoded: &mut WireOwnedBytes, bytes: WireBytes<'_>);

    /// Read a length-prefixed owned byte vector.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on truncated input.
    fn read_bytes(&self, unread: &mut WireBytes<'_>) -> Result<WireOwnedBytes, PackDecodeFault>;

    /// Write a length-prefixed UTF-8 string slice.
    fn write_str(&self, encoded: &mut WireOwnedBytes, text: WireStr<'_>);

    /// Read and UTF-8 validate a length-prefixed string.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on truncated or non-UTF-8 input.
    fn read_string(&self, unread: &mut WireBytes<'_>) -> Result<WireString, PackDecodeFault>;
}
