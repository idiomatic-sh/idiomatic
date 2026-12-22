//! Bound program payload codec and versioned `.ryopack` frame conversion.
//!
//! Frame layout (prior to adapter checksum + wire envelope):
//! `[5B b"RYPK\x01"] [u64 LE build_len + UTF-8 build] [32B group_key] [payload]`.

use super::super::super::constants::{GROUP_KEY_BYTES, PACK_FILE_HEADER, PACK_U64_BYTES};
use super::super::super::types::{
    EncodedPack, PackBuildIdentity, PackDecodeFault, PackFrameFault, PackGroupKey, PackVersion,
    VersionLabel,
};
use super::super::pack_wire::types::WireBytes;
use super::super::program_codec::interface::ProgramCodecServicePort;
use super::interface::FrameCodecServicePort;
use instrumentation::Instruments;
use ryo_programs::load::types::Programs;
use ryo_programs::program_snapshot::types::{ProgramsRestoreFault, ProgramsSnapshot};

/// Non-bare byte length wrapper for header framing helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FrameLength(usize);

/// Borrowed cursor slice advancing across `.ryopack` header bytes.
#[derive(Clone, Copy, Debug)]
struct FrameCursor<'a>(&'a [u8]);

/// Reads exactly `count` bytes from `cursor`, returning `Truncated` on short input.
fn take_bytes<'a>(
    cursor: &mut FrameCursor<'a>,
    count: FrameLength,
) -> Result<WireBytes<'a>, PackFrameFault> {
    let Some((head, rest)) = cursor.0.split_at_checked(count.0) else {
        return Err(PackFrameFault::Truncated);
    };
    cursor.0 = rest;
    Ok(WireBytes(head))
}

/// Reads an 8-byte little-endian length prefix from `cursor`.
fn take_len(cursor: &mut FrameCursor<'_>) -> Result<FrameLength, PackFrameFault> {
    let raw = take_bytes(cursor, FrameLength(PACK_U64_BYTES))?;
    let arr: [u8; PACK_U64_BYTES] = raw.0.try_into().map_err(|_err| PackFrameFault::Truncated)?;
    let len = usize::try_from(u64::from_le_bytes(arr)).map_err(|_err| PackFrameFault::Truncated)?;
    Ok(FrameLength(len))
}

/// Frames an encoded payload with its magic header, build identity, and group key.
fn frame_payload(
    identity: &PackBuildIdentity,
    group_key: PackGroupKey,
    encoded_payload: WireBytes<'_>,
) -> EncodedPack {
    let build_bytes = identity.as_ref().as_bytes();
    let build_len = u64::try_from(build_bytes.len()).unwrap_or(u64::MAX);
    let estimated_len = PACK_FILE_HEADER.len()
        + PACK_U64_BYTES
        + build_bytes.len()
        + GROUP_KEY_BYTES
        + encoded_payload.0.len();

    let mut framed = Vec::with_capacity(estimated_len);
    framed.extend_from_slice(&PACK_FILE_HEADER);
    framed.extend_from_slice(&build_len.to_le_bytes());
    framed.extend_from_slice(build_bytes);
    framed.extend_from_slice(&group_key.0);
    framed.extend_from_slice(encoded_payload.0);
    EncodedPack(framed)
}

/// Verifies a `.ryopack` frame header, build identity, and group key, returning its payload slice.
fn checked_payload<'a>(
    frame: WireBytes<'a>,
    expected_identity: &PackBuildIdentity,
    expected_key: PackGroupKey,
) -> Result<WireBytes<'a>, PackFrameFault> {
    let Some((magic, rest)) = frame.0.split_at_checked(PACK_FILE_HEADER.len()) else {
        return Err(PackFrameFault::InvalidHeader);
    };
    if magic != PACK_FILE_HEADER.as_slice() {
        return Err(PackFrameFault::InvalidHeader);
    }

    let mut cursor = FrameCursor(rest);
    let build_len = take_len(&mut cursor)?;
    let build_slice = take_bytes(&mut cursor, build_len)?;
    let build_str =
        std::str::from_utf8(build_slice.0).map_err(|_err| PackFrameFault::InvalidUtf8)?;
    if build_str != expected_identity.as_ref() {
        return Err(PackFrameFault::BuildMismatch);
    }

    let key_slice = take_bytes(&mut cursor, FrameLength(GROUP_KEY_BYTES))?;
    if key_slice.0 != expected_key.0.as_slice() {
        return Err(PackFrameFault::KeyMismatch);
    }

    Ok(WireBytes(cursor.0))
}

/// Maps a binary payload decode fault into [`PackFrameFault`].
const fn map_decode_fault(fault: PackDecodeFault) -> PackFrameFault {
    match fault {
        PackDecodeFault::InvalidPayload => PackFrameFault::InvalidPayload,
        PackDecodeFault::InvalidDomain => PackFrameFault::InvalidDomain,
    }
}

/// The versioned frame envelope around the selected binary payload format.
#[derive(Debug)]
pub(super) struct FrameCodecService<I, FrameFramePayload> {
    /// Recorder shared with the payload codec and load adapter.
    instruments: I,
    /// Frame payload.
    format: FrameFramePayload,
}
/// Frame payload.
pub(super) struct FrameFramePayload<P, R> {
    /// Payload format for both cache hits and misses.
    payload: P,
    /// Validates and restores a decoded snapshot.
    restore: R,
}

impl<
    P: ProgramCodecServicePort<Instruments = I>,
    R: Fn(ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault> + Send + Sync,
    I: Instruments,
> FrameCodecService<I, FrameFramePayload<P, R>>
{
    /// Bind the payload format once for the cache lifetime.
    pub(super) const fn new(payload: P, restore: R, instruments: I) -> Self {
        Self {
            instruments,
            format: FrameFramePayload { payload, restore },
        }
    }
}

impl<
    P: ProgramCodecServicePort<Instruments = I>,
    R: Fn(ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault> + Send + Sync,
    I: Instruments,
> FrameCodecServicePort for FrameCodecService<I, FrameFramePayload<P, R>>
{
    type Instruments = I;
    const VERSION: PackVersion = PackVersion {
        frame: VersionLabel(PACK_FILE_HEADER),
        payload: P::PAYLOAD_VERSION,
    };

    fn encode_pack(
        &self,
        build: &PackBuildIdentity,
        group_key: PackGroupKey,
        programs: &Programs,
    ) -> Result<EncodedPack, PackFrameFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::encode_pack)).into(),
            || {
                let encoded_payload = self.format.payload.encode_programs_payload(programs)?;
                Ok(frame_payload(
                    build,
                    group_key,
                    WireBytes(encoded_payload.0.as_slice()),
                ))
            },
        )
    }

    fn decode_pack(
        &self,
        frame: EncodedPack,
        expected_build: &PackBuildIdentity,
        expected_key: PackGroupKey,
    ) -> Result<Programs, PackFrameFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::decode_pack)).into(),
            || {
                let payload =
                    checked_payload(WireBytes(frame.0.as_slice()), expected_build, expected_key)?;
                let snapshot = self
                    .format
                    .payload
                    .decode_programs_payload(payload)
                    .map_err(map_decode_fault)?;
                drop(frame);
                (self.format.restore)(snapshot).map_err(|_err| PackFrameFault::InvalidDomain)
            },
        )
    }
}
