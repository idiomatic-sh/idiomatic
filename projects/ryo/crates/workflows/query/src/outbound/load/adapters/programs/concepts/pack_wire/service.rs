//! Fail-closed binary wire encoding and decoding primitives (LEB128 varints, fixed integers,
//! length-prefixed slices, and recursion-safe collection readers).
use super::interface::PackWireServicePort;
use super::types::{
    WireBytes, WireDepth, WireI64, WireI128, WireLen, WireOwnedBytes, WireStr, WireString, WireTag,
    WireU8, WireU16, WireU32, WireU64, WireVecHeader,
};
use crate::outbound::load::adapters::programs::types::PackDecodeFault;
use instrumentation::Instruments;

/// Maximum LEB128 continuation shift for a 64-bit unsigned integer (`9 * 7 = 63`).
const MAX_VARINT_SHIFT: u32 = 63;

/// Maximum recursive nesting depth accepted while decoding tree structures from wire bytes.
const MAX_WIRE_DEPTH: u8 = 128;

/// Upper bound on eager `Vec::with_capacity` preallocation so forged length prefixes cannot
/// amplify small wire buffers into multi-gigabyte allocations before failing at EOF.
const MAX_VEC_PREALLOC: usize = 1024;

/// [`PackWireServicePort`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(super) struct PackWireService<I> {
    /// Recorder supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> PackWireService<I> {
    /// Bind the dependencies once for all groups.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> PackWireServicePort for PackWireService<I> {
    type Instruments = I;

    fn descend_depth(&self, depth: WireDepth) -> Result<WireDepth, PackDecodeFault> {
        if depth.0 >= MAX_WIRE_DEPTH {
            Err(PackDecodeFault::InvalidPayload)
        } else {
            Ok(WireDepth(depth.0 + 1_u8))
        }
    }

    fn writer_with_bytes(&self, pool: WireBytes<'_>) -> WireOwnedBytes {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::writer_with_bytes)).into(),
            || {
                let mut encoded = WireOwnedBytes::default();
                self.write_bytes(&mut encoded, pool);
                encoded
            },
        )
    }

    fn check_exhausted(&self, unread: WireBytes<'_>) -> Result<(), PackDecodeFault> {
        if unread.0.is_empty() {
            Ok(())
        } else {
            Err(PackDecodeFault::InvalidPayload)
        }
    }

    fn write_tag(&self, encoded: &mut WireOwnedBytes, tag: WireTag) {
        encoded.0.push(tag.0);
    }

    fn read_tag(&self, unread: &mut WireBytes<'_>) -> Result<WireTag, PackDecodeFault> {
        let slice = take_slice(unread, WireLen(1_usize))?;
        let byte = slice
            .0
            .first()
            .copied()
            .ok_or(PackDecodeFault::InvalidPayload)?;
        Ok(WireTag(byte))
    }

    fn write_u8(&self, encoded: &mut WireOwnedBytes, value: WireU8) {
        encoded.0.push(value.0);
    }

    fn read_u8(&self, unread: &mut WireBytes<'_>) -> Result<WireU8, PackDecodeFault> {
        let tag = self.read_tag(unread)?;
        Ok(WireU8(tag.0))
    }

    fn write_u64(&self, encoded: &mut WireOwnedBytes, value: WireU64) {
        let mut rem = value.0;
        loop {
            let low = u8::try_from(rem & 0x7F_u64).unwrap_or(0_u8);
            rem >>= 7_u32;
            if rem == 0_u64 {
                encoded.0.push(low);
                break;
            }
            encoded.0.push(low | 0x80_u8);
        }
    }

    fn read_u64(&self, unread: &mut WireBytes<'_>) -> Result<WireU64, PackDecodeFault> {
        let mut out = 0_u64;
        let mut shift = 0_u32;
        loop {
            let byte = self.read_tag(unread)?.0;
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

    fn write_u64_fixed(&self, encoded: &mut WireOwnedBytes, value: WireU64) {
        encoded.0.extend_from_slice(&value.0.to_le_bytes());
    }

    fn read_u64_fixed(&self, unread: &mut WireBytes<'_>) -> Result<WireU64, PackDecodeFault> {
        let slice = take_slice(unread, WireLen(8_usize))?;
        let arr: [u8; 8] = slice
            .0
            .try_into()
            .map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireU64(u64::from_le_bytes(arr)))
    }

    fn write_u16(&self, encoded: &mut WireOwnedBytes, value: WireU16) {
        self.write_u64(encoded, WireU64(u64::from(value.0)));
    }

    fn read_u16(&self, unread: &mut WireBytes<'_>) -> Result<WireU16, PackDecodeFault> {
        let raw = self.read_u64(unread)?;
        let val = u16::try_from(raw.0).map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireU16(val))
    }

    fn write_u32(&self, encoded: &mut WireOwnedBytes, value: WireU32) {
        self.write_u64(encoded, WireU64(u64::from(value.0)));
    }

    fn read_u32(&self, unread: &mut WireBytes<'_>) -> Result<WireU32, PackDecodeFault> {
        let raw = self.read_u64(unread)?;
        let val = u32::try_from(raw.0).map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireU32(val))
    }

    fn write_i64(&self, encoded: &mut WireOwnedBytes, value: WireI64) {
        let zigzag = ((value.0 << 1_u32) ^ (value.0 >> 63_u32)).cast_unsigned();
        self.write_u64(encoded, WireU64(zigzag));
    }

    fn read_i64(&self, unread: &mut WireBytes<'_>) -> Result<WireI64, PackDecodeFault> {
        let raw = self.read_u64(unread)?.0;
        let decoded = (raw >> 1_u32).cast_signed() ^ -((raw & 1_u64).cast_signed());
        Ok(WireI64(decoded))
    }

    fn write_i128(&self, encoded: &mut WireOwnedBytes, value: WireI128) {
        encoded.0.extend_from_slice(&value.0.to_le_bytes());
    }

    fn read_i128(&self, unread: &mut WireBytes<'_>) -> Result<WireI128, PackDecodeFault> {
        let slice = take_slice(unread, WireLen(16_usize))?;
        let arr: [u8; 16] = slice
            .0
            .try_into()
            .map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireI128(i128::from_le_bytes(arr)))
    }

    fn write_len(&self, encoded: &mut WireOwnedBytes, len: WireLen) {
        self.write_u64(encoded, WireU64(u64::try_from(len.0).unwrap_or(u64::MAX)));
    }

    fn read_len(&self, unread: &mut WireBytes<'_>) -> Result<WireLen, PackDecodeFault> {
        let raw = self.read_u64(unread)?;
        let len = usize::try_from(raw.0).map_err(|_err| PackDecodeFault::InvalidPayload)?;
        if len > unread.0.len() {
            return Err(PackDecodeFault::InvalidPayload);
        }
        Ok(WireLen(len))
    }

    fn read_vec_header(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<WireVecHeader, PackDecodeFault> {
        let count = self.read_len(unread)?;
        Ok(WireVecHeader {
            count,
            prealloc: WireLen(count.0.min(MAX_VEC_PREALLOC)),
        })
    }

    fn write_bytes(&self, encoded: &mut WireOwnedBytes, bytes: WireBytes<'_>) {
        self.write_len(encoded, WireLen(bytes.0.len()));
        encoded.0.extend_from_slice(bytes.0);
    }

    fn read_bytes(&self, unread: &mut WireBytes<'_>) -> Result<WireOwnedBytes, PackDecodeFault> {
        let len = self.read_len(unread)?;
        let slice = take_slice(unread, len)?;
        Ok(WireOwnedBytes(slice.0.to_vec()))
    }

    fn write_str(&self, encoded: &mut WireOwnedBytes, text: WireStr<'_>) {
        self.write_bytes(encoded, WireBytes(text.0.as_bytes()));
    }

    fn read_string(&self, unread: &mut WireBytes<'_>) -> Result<WireString, PackDecodeFault> {
        let len = self.read_len(unread)?;
        let slice = take_slice(unread, len)?;
        let text = std::str::from_utf8(slice.0).map_err(|_err| PackDecodeFault::InvalidPayload)?;
        Ok(WireString(text.to_owned()))
    }
}

/// Take exactly `len` bytes or leave the current slice intact.
/// Any length prefix already read by the caller stays consumed.
fn take_slice<'a>(
    unread: &mut WireBytes<'a>,
    len: WireLen,
) -> Result<WireBytes<'a>, PackDecodeFault> {
    let (field, rest) = unread
        .0
        .split_at_checked(len.0)
        .ok_or(PackDecodeFault::InvalidPayload)?;
    unread.0 = rest;
    Ok(WireBytes(field))
}
