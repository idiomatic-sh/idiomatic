//! Fail-closed binary wire encoding and decoding primitives (LEB128 varints, fixed integers,
//! length-prefixed slices, and recursion-safe collection readers).

use super::types::{
    WireBytes, WireDepth, WireI64, WireI128, WireLen, WireOffset, WireOwnedBytes, WireReader,
    WireStr, WireString, WireTag, WireU8, WireU16, WireU32, WireU64, WireWriter,
};
use crate::outbound::load::adapters::programs::types::PackDecodeFault;

/// Maximum LEB128 continuation shift for a 64-bit unsigned integer (`9 * 7 = 63`).
const MAX_VARINT_SHIFT: u32 = 63;

/// Maximum recursive nesting depth accepted while decoding tree structures from wire bytes.
const MAX_WIRE_DEPTH: u8 = 128;

/// Upper bound on eager `Vec::with_capacity` preallocation so forged length prefixes cannot
/// amplify small wire buffers into multi-gigabyte allocations before failing at EOF.
const MAX_VEC_PREALLOC: usize = 1024;

/// Compact fail-closed binary wire reader/writer for `.ryopack` payload serialization.
pub(in crate::outbound::load) trait PackWire: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Increment recursive decode depth, rejecting inputs deeper than [`MAX_WIRE_DEPTH`].
    fn descend_depth(&self, depth: WireDepth) -> Result<WireDepth, PackDecodeFault>;
    /// Start a binary payload with its length-prefixed byte pool.
    fn writer_with_bytes(&self, pool: WireBytes<'_>) -> WireWriter;
    /// Construct a [`WireReader`] positioned at byte 0 of `bytes`.
    fn reader_new<'a>(&self, bytes: WireBytes<'a>) -> WireReader<'a>;
    /// Verify that `reader` consumed every byte of its buffer.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] if unconsumed trailing bytes remain.
    fn finish_reader(&self, reader: &WireReader<'_>) -> Result<(), PackDecodeFault>;
    /// Write a single tag byte.
    fn write_tag(&self, writer: &mut WireWriter, tag: WireTag);
    /// Read a single tag byte.
    fn read_tag(&self, reader: &mut WireReader<'_>) -> Result<WireTag, PackDecodeFault>;
    /// Write an unsigned 8-bit integer.
    fn write_u8(&self, writer: &mut WireWriter, value: WireU8);
    /// Read an unsigned 8-bit integer.
    fn read_u8(&self, reader: &mut WireReader<'_>) -> Result<WireU8, PackDecodeFault>;
    /// Write an unsigned 64-bit integer as LEB128 varint.
    fn write_u64(&self, writer: &mut WireWriter, value: WireU64);
    /// Read an unsigned 64-bit LEB128 varint, rejecting overlong, non-canonical, or overflowing encodings.
    fn read_u64(&self, reader: &mut WireReader<'_>) -> Result<WireU64, PackDecodeFault>;
    /// Write a fixed 8-byte little-endian `u64` (ideal for hashes, bit patterns, and words).
    fn write_u64_fixed(&self, writer: &mut WireWriter, value: WireU64);
    /// Read a fixed 8-byte little-endian `u64`.
    fn read_u64_fixed(&self, reader: &mut WireReader<'_>) -> Result<WireU64, PackDecodeFault>;
    /// Write an unsigned 16-bit integer as LEB128 varint.
    fn write_u16(&self, writer: &mut WireWriter, value: WireU16);
    /// Read an unsigned 16-bit LEB128 varint.
    fn read_u16(&self, reader: &mut WireReader<'_>) -> Result<WireU16, PackDecodeFault>;
    /// Write an unsigned 32-bit integer as LEB128 varint.
    fn write_u32(&self, writer: &mut WireWriter, value: WireU32);
    /// Read an unsigned 32-bit LEB128 varint.
    fn read_u32(&self, reader: &mut WireReader<'_>) -> Result<WireU32, PackDecodeFault>;
    /// Write a signed 64-bit integer using zigzag + LEB128 varint.
    fn write_i64(&self, writer: &mut WireWriter, value: WireI64);
    /// Read a zigzag + LEB128 signed 64-bit integer.
    fn read_i64(&self, reader: &mut WireReader<'_>) -> Result<WireI64, PackDecodeFault>;
    /// Write a signed 128-bit integer in fixed 16-byte little-endian format.
    fn write_i128(&self, writer: &mut WireWriter, value: WireI128);
    /// Read a fixed 16-byte little-endian `i128`.
    fn read_i128(&self, reader: &mut WireReader<'_>) -> Result<WireI128, PackDecodeFault>;
    /// Write a `usize` collection or slice length as a varint.
    fn write_len(&self, writer: &mut WireWriter, len: WireLen);
    /// Read a length bounded by the remaining unread bytes so corrupt payloads can never OOM.
    fn read_len(&self, reader: &mut WireReader<'_>) -> Result<WireLen, PackDecodeFault>;
    /// Write a length-prefixed byte slice.
    fn write_bytes(&self, writer: &mut WireWriter, bytes: WireBytes<'_>);
    /// Read a length-prefixed owned byte vector.
    fn read_bytes(&self, reader: &mut WireReader<'_>) -> Result<WireOwnedBytes, PackDecodeFault>;
    /// Write a length-prefixed UTF-8 string slice.
    fn write_str(&self, writer: &mut WireWriter, text: WireStr<'_>);
    /// Read and UTF-8 validate a length-prefixed string.
    fn read_string(&self, reader: &mut WireReader<'_>) -> Result<WireString, PackDecodeFault>;
    /// Write a length-prefixed slice of items using `write_item`.
    fn write_slice<T, F>(&self, writer: &mut WireWriter, items: &[T], write_item: F)
    where
        F: FnMut(&mut WireWriter, &T);
    /// Encode a length-prefixed list, aborting on the first unrepresentable element.
    fn try_write_slice<T, F, E>(
        &self,
        writer: &mut WireWriter,
        items: &[T],
        write_item: F,
    ) -> Result<(), E>
    where
        F: FnMut(&mut WireWriter, &T) -> Result<(), E>;

    /// Read a length-prefixed `Vec<T>` using `read_item`, capping eager preallocation to prevent
    /// allocation amplification on forged length prefixes.
    fn read_vec<T, F>(
        &self,
        reader: &mut WireReader<'_>,
        read_item: F,
    ) -> Result<Vec<T>, PackDecodeFault>
    where
        F: FnMut(&mut WireReader<'_>) -> Result<T, PackDecodeFault>;
}

/// [`PackWire`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct PackWireService<I> {
    /// Recorder supplied by the load factory.
    instruments: I,
}

impl<I: instrumentation::Instruments> PackWireService<I> {
    /// Bind the dependencies once for all groups.
    pub(in crate::outbound::load) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: instrumentation::Instruments> PackWire for PackWireService<I> {
    type Instruments = I;

    fn descend_depth(&self, depth: WireDepth) -> Result<WireDepth, PackDecodeFault> {
        if depth.0 >= MAX_WIRE_DEPTH {
            Err(PackDecodeFault::InvalidPayload)
        } else {
            Ok(WireDepth(depth.0 + 1_u8))
        }
    }

    fn writer_with_bytes(&self, pool: WireBytes<'_>) -> WireWriter {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::writer_with_bytes)).into(),
            || {
                let mut writer = WireWriter::default();
                self.write_bytes(&mut writer, pool);
                writer
            },
        )
    }

    fn reader_new<'a>(&self, bytes: WireBytes<'a>) -> WireReader<'a> {
        WireReader {
            bytes,
            pos: WireOffset(0_usize),
        }
    }

    fn finish_reader(&self, reader: &WireReader<'_>) -> Result<(), PackDecodeFault> {
        if reader.pos.0 == reader.bytes.0.len() {
            Ok(())
        } else {
            Err(PackDecodeFault::InvalidPayload)
        }
    }

    fn write_tag(&self, writer: &mut WireWriter, tag: WireTag) {
        writer.bytes.0.push(tag.0);
    }

    fn read_tag(&self, reader: &mut WireReader<'_>) -> Result<WireTag, PackDecodeFault> {
        let slice = take_slice(reader, WireLen(1_usize))?;
        let byte = slice
            .0
            .first()
            .copied()
            .ok_or(PackDecodeFault::InvalidPayload)?;
        Ok(WireTag(byte))
    }

    fn write_u8(&self, writer: &mut WireWriter, value: WireU8) {
        writer.bytes.0.push(value.0);
    }

    fn read_u8(&self, reader: &mut WireReader<'_>) -> Result<WireU8, PackDecodeFault> {
        let tag = self.read_tag(reader)?;
        Ok(WireU8(tag.0))
    }

    fn write_u64(&self, writer: &mut WireWriter, value: WireU64) {
        let mut rem = value.0;
        loop {
            let low = u8::try_from(rem & 0x7F_u64).unwrap_or(0_u8);
            rem >>= 7_u32;
            if rem == 0_u64 {
                writer.bytes.0.push(low);
                break;
            }
            writer.bytes.0.push(low | 0x80_u8);
        }
    }

    fn read_u64(&self, reader: &mut WireReader<'_>) -> Result<WireU64, PackDecodeFault> {
        let mut out = 0_u64;
        let mut shift = 0_u32;
        loop {
            let byte = self.read_tag(reader)?.0;
            if (shift == MAX_VARINT_SHIFT && byte > 1_u8) || (shift > 0_u32 && byte == 0_u8) {
                return Err(PackDecodeFault::InvalidPayload);
            }
            out |= u64::from(byte & 0x7F_u8) << shift;
            if (byte & 0x80_u8) == 0_u8 {
                return Ok(WireU64(out));
            }
            shift = shift
                .checked_add(7_u32)
                .ok_or(PackDecodeFault::InvalidPayload)?;
            if shift > MAX_VARINT_SHIFT {
                return Err(PackDecodeFault::InvalidPayload);
            }
        }
    }

    fn write_u64_fixed(&self, writer: &mut WireWriter, value: WireU64) {
        writer.bytes.0.extend_from_slice(&value.0.to_le_bytes());
    }

    fn read_u64_fixed(&self, reader: &mut WireReader<'_>) -> Result<WireU64, PackDecodeFault> {
        let slice = take_slice(reader, WireLen(8_usize))?;
        let arr: [u8; 8] = slice
            .0
            .try_into()
            .map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireU64(u64::from_le_bytes(arr)))
    }

    fn write_u16(&self, writer: &mut WireWriter, value: WireU16) {
        self.write_u64(writer, WireU64(u64::from(value.0)));
    }

    fn read_u16(&self, reader: &mut WireReader<'_>) -> Result<WireU16, PackDecodeFault> {
        let raw = self.read_u64(reader)?;
        let val = u16::try_from(raw.0).map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireU16(val))
    }

    fn write_u32(&self, writer: &mut WireWriter, value: WireU32) {
        self.write_u64(writer, WireU64(u64::from(value.0)));
    }

    fn read_u32(&self, reader: &mut WireReader<'_>) -> Result<WireU32, PackDecodeFault> {
        let raw = self.read_u64(reader)?;
        let val = u32::try_from(raw.0).map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireU32(val))
    }

    fn write_i64(&self, writer: &mut WireWriter, value: WireI64) {
        let zigzag = ((value.0 << 1_u32) ^ (value.0 >> 63_u32)).cast_unsigned();
        self.write_u64(writer, WireU64(zigzag));
    }

    fn read_i64(&self, reader: &mut WireReader<'_>) -> Result<WireI64, PackDecodeFault> {
        let raw = self.read_u64(reader)?.0;
        let decoded = (raw >> 1_u32).cast_signed() ^ -((raw & 1_u64).cast_signed());
        Ok(WireI64(decoded))
    }

    fn write_i128(&self, writer: &mut WireWriter, value: WireI128) {
        writer.bytes.0.extend_from_slice(&value.0.to_le_bytes());
    }

    fn read_i128(&self, reader: &mut WireReader<'_>) -> Result<WireI128, PackDecodeFault> {
        let slice = take_slice(reader, WireLen(16_usize))?;
        let arr: [u8; 16] = slice
            .0
            .try_into()
            .map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireI128(i128::from_le_bytes(arr)))
    }

    fn write_len(&self, writer: &mut WireWriter, len: WireLen) {
        self.write_u64(writer, WireU64(u64::try_from(len.0).unwrap_or(u64::MAX)));
    }

    fn read_len(&self, reader: &mut WireReader<'_>) -> Result<WireLen, PackDecodeFault> {
        let raw = self.read_u64(reader)?;
        let len = usize::try_from(raw.0).map_err(|_err| PackDecodeFault::InvalidPayload)?;
        if len > remaining(reader).0 {
            return Err(PackDecodeFault::InvalidPayload);
        }
        Ok(WireLen(len))
    }

    fn write_bytes(&self, writer: &mut WireWriter, bytes: WireBytes<'_>) {
        self.write_len(writer, WireLen(bytes.0.len()));
        writer.bytes.0.extend_from_slice(bytes.0);
    }

    fn read_bytes(&self, reader: &mut WireReader<'_>) -> Result<WireOwnedBytes, PackDecodeFault> {
        let len = self.read_len(reader)?;
        let slice = take_slice(reader, len)?;
        Ok(WireOwnedBytes(slice.0.to_vec()))
    }

    fn write_str(&self, writer: &mut WireWriter, text: WireStr<'_>) {
        self.write_bytes(writer, WireBytes(text.0.as_bytes()));
    }

    fn read_string(&self, reader: &mut WireReader<'_>) -> Result<WireString, PackDecodeFault> {
        let len = self.read_len(reader)?;
        let slice = take_slice(reader, len)?;
        let text = std::str::from_utf8(slice.0).map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireString(text.to_owned()))
    }

    fn write_slice<T, F>(&self, writer: &mut WireWriter, items: &[T], mut write_item: F)
    where
        F: FnMut(&mut WireWriter, &T),
    {
        self.write_len(writer, WireLen(items.len()));
        for item in items {
            write_item(writer, item);
        }
    }

    fn try_write_slice<T, F, E>(
        &self,
        writer: &mut WireWriter,
        items: &[T],
        mut write_item: F,
    ) -> Result<(), E>
    where
        F: FnMut(&mut WireWriter, &T) -> Result<(), E>,
    {
        self.write_len(writer, WireLen(items.len()));
        for item in items {
            write_item(writer, item)?;
        }
        Ok(())
    }

    fn read_vec<T, F>(
        &self,
        reader: &mut WireReader<'_>,
        mut read_item: F,
    ) -> Result<Vec<T>, PackDecodeFault>
    where
        F: FnMut(&mut WireReader<'_>) -> Result<T, PackDecodeFault>,
    {
        let len = self.read_len(reader)?;
        let mut out = Vec::with_capacity(len.0.min(MAX_VEC_PREALLOC));
        for _ in 0..len.0 {
            out.push(read_item(reader)?);
        }
        Ok(out)
    }
}
/// Return the remaining unread byte count in `reader`.
const fn remaining(reader: &WireReader<'_>) -> WireLen {
    WireLen(reader.bytes.0.len().saturating_sub(reader.pos.0))
}

/// Read exactly `len` bytes from `reader`, advancing the cursor.
fn take_slice<'a>(
    reader: &mut WireReader<'a>,
    len: WireLen,
) -> Result<WireBytes<'a>, PackDecodeFault> {
    let end = reader
        .pos
        .0
        .checked_add(len.0)
        .ok_or(PackDecodeFault::InvalidPayload)?;
    let slice = reader
        .bytes
        .0
        .get(reader.pos.0..end)
        .ok_or(PackDecodeFault::InvalidPayload)?;
    reader.pos = WireOffset(end);
    Ok(WireBytes(slice))
}
