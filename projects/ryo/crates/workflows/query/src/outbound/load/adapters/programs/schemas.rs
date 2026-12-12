//! On-disk `.ryopack` checksummed wire framing and checked `CompiledPackSchema` conversions.
//!
//! Frame layout:
//! `[32B BLAKE3(body)] [5B b"RYPK\x01"] [u64 LE build_len + UTF-8 build] [32B group_key] [postcard CompiledPackSchema]`.

use super::concepts::pack_wire::types::WireBytes;
use super::concepts::program_codec::service::ProgramEncoder;
use super::concepts::program_codec::service::decode_programs_payload;
use super::constants::{GROUP_KEY_BYTES, PACK_CHECKSUM_BYTES, PACK_FILE_HEADER, PACK_U64_BYTES};
use super::types::{EncodedPack, PackDecodeFault, PackGroupKey};
use crate::outbound::load::types::PackBuildIdentity;
use ryo_programs::{Programs, ProgramsSnapshot, restore_programs, snapshot_programs};
use serde::{Deserialize, Serialize};

/// Non-bare byte length wrapper for header framing helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LengthSchema(usize);

/// Borrowed cursor slice advancing across `.ryopack` header bytes.
#[derive(Clone, Copy, Debug)]
struct CursorSchema<'a>(&'a [u8]);

/// Top-level postcard wire container borrowing a compiled `.ryopack` payload without copying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CompiledPackSchema<'a> {
    /// Compact binary wire encoding of [`ryo_programs::ProgramsSnapshot`].
    #[serde(borrow)]
    payload: &'a [u8],
}

/// Why an on-disk `.ryopack` frame was rejected as corrupt, incompatible, or invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CompiledPackSchemaError {
    /// File was shorter than the leading checksum.
    TooShort,
    /// Leading `blake3` digest did not match the body bytes.
    ChecksumMismatch,
    /// Magic header did not match [`PACK_FILE_HEADER`].
    InvalidHeader,
    /// Header length prefix, slice, or group key was truncated.
    Truncated,
    /// Embedded build identity bytes were not valid UTF-8.
    InvalidUtf8,
    /// Embedded build identity did not match the active binary.
    BuildMismatch,
    /// Embedded group key did not match the requested `LoadGroup`.
    KeyMismatch,
    /// Postcard or binary payload failed to decode or left trailing unconsumed bytes.
    InvalidPayload,
    /// Deserialized snapshot failed domain validation (`restore_programs`).
    InvalidDomain,
}

/// Maps a binary payload decode fault into [`CompiledPackSchemaError`].
const fn map_decode_fault(fault: PackDecodeFault) -> CompiledPackSchemaError {
    match fault {
        PackDecodeFault::InvalidPayload => CompiledPackSchemaError::InvalidPayload,
        PackDecodeFault::InvalidDomain => CompiledPackSchemaError::InvalidDomain,
    }
}

impl TryFrom<CompiledPackSchema<'_>> for ProgramsSnapshot {
    type Error = CompiledPackSchemaError;

    fn try_from(schema: CompiledPackSchema<'_>) -> Result<Self, Self::Error> {
        decode_programs_payload(WireBytes(schema.payload)).map_err(map_decode_fault)
    }
}

/// Frame a compiled program using the cache's bound payload encoder.
#[derive(Debug)]
pub(super) struct PackEncoder<I> {
    /// Binary payload writer.
    programs: ProgramEncoder<I>,
}

impl<I: instrumentation::Instruments> PackEncoder<I> {
    /// Bind the complete writing path when configuring the cache.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            programs: ProgramEncoder::new(instruments),
        }
    }

    /// Encodes a refusal-free [`Programs`] into a checksummed `.ryopack` frame ready for atomic persistence.
    ///
    /// Returns `None` if `programs` contains refusals or serialization fails.
    #[must_use = "persist or decode the encoded .ryopack bytes"]
    pub(super) fn encode_pack(
        &self,
        build: &PackBuildIdentity,
        group_key: PackGroupKey,
        programs: &Programs,
    ) -> Option<EncodedPack> {
        let snapshot = match snapshot_programs(programs) {
            Ok(snap) => snap,
            Err(_err) => return None,
        };
        let encoded_payload = self.programs.encode_programs_payload(&snapshot);
        drop(snapshot);

        let build_bytes = build.as_ref().as_bytes();
        let build_len = u64::try_from(build_bytes.len()).unwrap_or(u64::MAX);
        let estimated_len = PACK_CHECKSUM_BYTES
            + PACK_FILE_HEADER.len()
            + PACK_U64_BYTES
            + build_bytes.len()
            + GROUP_KEY_BYTES
            + encoded_payload.0.len()
            + PACK_U64_BYTES;

        let mut framed = Vec::with_capacity(estimated_len);
        framed.extend_from_slice(&[0_u8; PACK_CHECKSUM_BYTES]);
        framed.extend_from_slice(&PACK_FILE_HEADER);
        framed.extend_from_slice(&build_len.to_le_bytes());
        framed.extend_from_slice(build_bytes);
        framed.extend_from_slice(&group_key.0);

        let schema = CompiledPackSchema {
            payload: encoded_payload.0.as_slice(),
        };
        let mut framed = match postcard::to_extend(&schema, framed) {
            Ok(bytes) => bytes,
            Err(_err) => return None,
        };
        drop(encoded_payload);

        let (checksum_slot, body) = framed.split_at_mut_checked(PACK_CHECKSUM_BYTES)?;
        let digest = blake3::hash(body);
        checksum_slot.copy_from_slice(digest.as_bytes());
        Some(EncodedPack(framed))
    }
}

/// Reads exactly `count` bytes from `cursor`, returning `Truncated` on short input.
fn take_bytes<'a>(
    cursor: &mut CursorSchema<'a>,
    count: LengthSchema,
) -> Result<&'a [u8], CompiledPackSchemaError> {
    let Some((head, rest)) = cursor.0.split_at_checked(count.0) else {
        return Err(CompiledPackSchemaError::Truncated);
    };
    cursor.0 = rest;
    Ok(head)
}

/// Reads an 8-byte little-endian length prefix from `cursor`.
fn take_len(cursor: &mut CursorSchema<'_>) -> Result<LengthSchema, CompiledPackSchemaError> {
    let raw = take_bytes(cursor, LengthSchema(PACK_U64_BYTES))?;
    let arr: [u8; PACK_U64_BYTES] = raw
        .try_into()
        .map_err(|_err| CompiledPackSchemaError::Truncated)?;
    let len = usize::try_from(u64::from_le_bytes(arr))
        .map_err(|_err| CompiledPackSchemaError::Truncated)?;
    Ok(LengthSchema(len))
}

/// Decodes and validates a checksummed `.ryopack` frame into [`Programs`], dropping the raw
/// frame bytes before domain restoration to bound peak heap usage.
///
/// # Errors
///
/// Returns [`CompiledPackSchemaError`] on short input, checksum mismatch, header/version mismatch,
/// build/group-key mismatch, trailing bytes, or invalid domain indices.
pub(super) fn decode_pack(
    frame: EncodedPack,
    expected_build: &PackBuildIdentity,
    expected_key: PackGroupKey,
) -> Result<Programs, CompiledPackSchemaError> {
    let snapshot = decode_snapshot(frame.0.as_slice(), expected_build, expected_key)?;
    drop(frame);
    restore_programs(snapshot).map_err(|_err| CompiledPackSchemaError::InvalidDomain)
}

/// Validates a checksummed `.ryopack` frame and decodes its [`ProgramsSnapshot`] without copying
/// the embedded payload bytes.
fn decode_snapshot(
    frame: &[u8],
    expected_build: &PackBuildIdentity,
    expected_key: PackGroupKey,
) -> Result<ProgramsSnapshot, CompiledPackSchemaError> {
    let Some((checksum, body)) = frame.split_at_checked(PACK_CHECKSUM_BYTES) else {
        return Err(CompiledPackSchemaError::TooShort);
    };
    if blake3::hash(body).as_bytes().as_slice() != checksum {
        return Err(CompiledPackSchemaError::ChecksumMismatch);
    }
    let Some((magic, rest)) = body.split_at_checked(PACK_FILE_HEADER.len()) else {
        return Err(CompiledPackSchemaError::InvalidHeader);
    };
    if magic != PACK_FILE_HEADER.as_slice() {
        return Err(CompiledPackSchemaError::InvalidHeader);
    }

    let mut cursor = CursorSchema(rest);
    let build_len = take_len(&mut cursor)?;
    let build_slice = take_bytes(&mut cursor, build_len)?;
    let build_str =
        std::str::from_utf8(build_slice).map_err(|_err| CompiledPackSchemaError::InvalidUtf8)?;
    if build_str != expected_build.as_ref() {
        return Err(CompiledPackSchemaError::BuildMismatch);
    }

    let key_slice = take_bytes(&mut cursor, LengthSchema(GROUP_KEY_BYTES))?;
    if key_slice != expected_key.0.as_slice() {
        return Err(CompiledPackSchemaError::KeyMismatch);
    }

    let (schema, trailing): (CompiledPackSchema<'_>, &[u8]) =
        postcard::take_from_bytes(cursor.0)
            .map_err(|_err| CompiledPackSchemaError::InvalidPayload)?;
    if !trailing.is_empty() {
        return Err(CompiledPackSchemaError::InvalidPayload);
    }
    ProgramsSnapshot::try_from(schema)
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
