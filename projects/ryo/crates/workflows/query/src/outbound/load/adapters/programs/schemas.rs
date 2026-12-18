//! On-disk `.ryopack` checksummed wire framing and checked `CompiledPackSchema` conversions.
//!
//! Frame layout:
//! `[32B BLAKE3(body)] [5B b"RYPK\x01"] [u64 LE build_len + UTF-8 build] [32B group_key] [postcard CompiledPackSchema]`.

use super::concepts::pack_wire::types::{WireBytes, WireOwnedBytes};
use super::concepts::program_codec::types::AdmissionTags;
use super::constants::{GROUP_KEY_BYTES, PACK_CHECKSUM_BYTES, PACK_FILE_HEADER, PACK_U64_BYTES};
use super::types::PackDecodeFault;
use crate::outbound::load::types::{EncodedPack, PackBuildIdentity, PackFrameFault, PackGroupKey};
use ryo_programs::load::types::{Admission, HostFiles, HostSlicing, InventoryNeed, LayoutUse};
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
    /// Compact binary wire encoding of [`ryo_programs::program_snapshot::types::ProgramsSnapshot`].
    #[serde(borrow)]
    payload: &'a [u8],
}

/// Wire framing inputs converted into a checksummed [`EncodedPack`].
struct FramePayloadSchema<'a> {
    /// Binary build identity embedded in the header.
    identity: &'a PackBuildIdentity,
    /// Canonical group key embedded in the header.
    group_key: PackGroupKey,
    /// Compact binary payload bytes.
    encoded_payload: WireOwnedBytes,
}

/// Wire verification inputs checked before borrowing payload bytes as [`WireBytes`].
struct VerifyPayloadSchema<'a> {
    /// Raw on-disk frame bytes.
    frame: WireBytes<'a>,
    /// Expected build identity for the active binary.
    expected_identity: &'a PackBuildIdentity,
    /// Expected group key for the requested load group.
    expected_key: PackGroupKey,
}

impl<'a> From<CompiledPackSchema<'a>> for WireBytes<'a> {
    fn from(schema: CompiledPackSchema<'a>) -> Self {
        Self(schema.payload)
    }
}

/// Reads exactly `count` bytes from `cursor`, returning `Truncated` on short input.
fn take_bytes<'a>(
    cursor: &mut CursorSchema<'a>,
    count: LengthSchema,
) -> Result<&'a [u8], PackFrameFault> {
    let Some((head, rest)) = cursor.0.split_at_checked(count.0) else {
        return Err(PackFrameFault::Truncated);
    };
    cursor.0 = rest;
    Ok(head)
}

/// Reads an 8-byte little-endian length prefix from `cursor`.
fn take_len(cursor: &mut CursorSchema<'_>) -> Result<LengthSchema, PackFrameFault> {
    let raw = take_bytes(cursor, LengthSchema(PACK_U64_BYTES))?;
    let arr: [u8; PACK_U64_BYTES] = raw.try_into().map_err(|_err| PackFrameFault::Truncated)?;
    let len = usize::try_from(u64::from_le_bytes(arr)).map_err(|_err| PackFrameFault::Truncated)?;
    Ok(LengthSchema(len))
}

/// Four binary admission flags in their persisted order.
struct AdmissionSchema(AdmissionTags);

impl AdmissionTags {
    /// Validate each tag before converting it to a domain policy.
    pub(in crate::outbound::load::adapters::programs) fn decode(
        self,
    ) -> Result<Admission, PackDecodeFault> {
        Admission::try_from(AdmissionSchema(self))
    }
}

impl TryFrom<AdmissionSchema> for Admission {
    type Error = PackDecodeFault;

    fn try_from(AdmissionSchema(tags): AdmissionSchema) -> Result<Self, Self::Error> {
        let [files_tag, slice_tag, inv_tag, layout_tag] = tags.0;
        let file_cells = match files_tag.0 {
            0_u8 => HostFiles::Keyed,
            1_u8 => HostFiles::Unkeyed,
            2..=u8::MAX => return Err(PackDecodeFault::InvalidPayload),
        };
        let sliced_host = match slice_tag.0 {
            0_u8 => HostSlicing::Sliced,
            1_u8 => HostSlicing::Unsliced,
            2..=u8::MAX => return Err(PackDecodeFault::InvalidPayload),
        };
        let file_inventory = match inv_tag.0 {
            0_u8 => InventoryNeed::Needed,
            1_u8 => InventoryNeed::Unneeded,
            2..=u8::MAX => return Err(PackDecodeFault::InvalidPayload),
        };
        let layout = match layout_tag.0 {
            0_u8 => LayoutUse::Proved,
            1_u8 => LayoutUse::Unproved,
            2..=u8::MAX => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(Admission {
            file_cells,
            sliced_host,
            file_inventory,
            layout,
        })
    }
}

impl TryFrom<FramePayloadSchema<'_>> for EncodedPack {
    type Error = PackFrameFault;

    fn try_from(schema: FramePayloadSchema<'_>) -> Result<Self, Self::Error> {
        let FramePayloadSchema {
            identity,
            group_key,
            encoded_payload,
        } = schema;
        let build_bytes = identity.as_ref().as_bytes();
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

        let container = CompiledPackSchema {
            payload: encoded_payload.0.as_slice(),
        };
        let mut framed = postcard::to_extend(&container, framed)
            .map_err(|_err| PackFrameFault::InvalidPayload)?;
        drop(encoded_payload);

        let (checksum_slot, body) = framed
            .split_at_mut_checked(PACK_CHECKSUM_BYTES)
            .ok_or(PackFrameFault::InvalidPayload)?;
        let digest = blake3::hash(body);
        checksum_slot.copy_from_slice(digest.as_bytes());
        Ok(EncodedPack(framed))
    }
}

impl<'a> TryFrom<VerifyPayloadSchema<'a>> for WireBytes<'a> {
    type Error = PackFrameFault;

    fn try_from(schema: VerifyPayloadSchema<'a>) -> Result<Self, Self::Error> {
        let VerifyPayloadSchema {
            frame,
            expected_identity,
            expected_key,
        } = schema;
        let Some((checksum, body)) = frame.0.split_at_checked(PACK_CHECKSUM_BYTES) else {
            return Err(PackFrameFault::TooShort);
        };
        if blake3::hash(body).as_bytes().as_slice() != checksum {
            return Err(PackFrameFault::ChecksumMismatch);
        }
        let Some((magic, rest)) = body.split_at_checked(PACK_FILE_HEADER.len()) else {
            return Err(PackFrameFault::InvalidHeader);
        };
        if magic != PACK_FILE_HEADER.as_slice() {
            return Err(PackFrameFault::InvalidHeader);
        }

        let mut cursor = CursorSchema(rest);
        let build_len = take_len(&mut cursor)?;
        let build_slice = take_bytes(&mut cursor, build_len)?;
        let build_str =
            std::str::from_utf8(build_slice).map_err(|_err| PackFrameFault::InvalidUtf8)?;
        if build_str != expected_identity.as_ref() {
            return Err(PackFrameFault::BuildMismatch);
        }

        let key_slice = take_bytes(&mut cursor, LengthSchema(GROUP_KEY_BYTES))?;
        if key_slice != expected_key.0.as_slice() {
            return Err(PackFrameFault::KeyMismatch);
        }

        let (container, trailing): (CompiledPackSchema<'_>, &[u8]) =
            postcard::take_from_bytes(cursor.0).map_err(|_err| PackFrameFault::InvalidPayload)?;
        if !trailing.is_empty() {
            return Err(PackFrameFault::InvalidPayload);
        }
        Ok(container.into())
    }
}

/// Frames an encoded payload with its header and leading `blake3` checksum.
pub(super) fn frame_payload(
    identity: &PackBuildIdentity,
    group_key: PackGroupKey,
    encoded_payload: WireOwnedBytes,
) -> Result<EncodedPack, PackFrameFault> {
    EncodedPack::try_from(FramePayloadSchema {
        identity,
        group_key,
        encoded_payload,
    })
}

/// Verifies a checksummed `.ryopack` frame and returns a borrow of its embedded payload bytes.
pub(super) fn checked_payload<'a>(
    frame: WireBytes<'a>,
    expected_identity: &PackBuildIdentity,
    expected_key: PackGroupKey,
) -> Result<WireBytes<'a>, PackFrameFault> {
    WireBytes::try_from(VerifyPayloadSchema {
        frame,
        expected_identity,
        expected_key,
    })
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
