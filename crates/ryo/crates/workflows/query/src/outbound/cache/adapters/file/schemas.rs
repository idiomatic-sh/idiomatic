//! Wire schema and checked conversions for `.ryo_cache/findings.bin`.

use super::constants::{CHECKSUM_BYTES, FILE_MAGIC, FILE_VERSION, U32_BYTES, U64_BYTES};
use crate::outbound::cache::constants::{KEPT_KEY_BYTES, MAX_KEPT_SCOPES};
use crate::outbound::cache::types::{
    BuildIdentity, Kept, KeptEntry, KeptKey, KeptRecord, KeptScope,
};
use std::collections::BTreeMap;

/// Encoded on-disk byte buffer for `.ryo_cache/findings.bin`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CacheFileBytesSchema(pub(super) Vec<u8>);

/// Decoded wire contents of `.ryo_cache/findings.bin` before domain cap validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct KeptFileSchema {
    /// Build identity header read from the file.
    pub(super) build: BuildIdentity,
    /// Ordered scopes decoded from the payload.
    pub(super) scopes: Vec<KeptEntry>,
}

/// Why an on-disk findings file was rejected as corrupt or incompatible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeptFileSchemaError {
    /// File shorter than the checksum plus header.
    TooShort,
    /// Leading `blake3` checksum did not match the body bytes.
    ChecksumMismatch,
    /// Magic header bytes did not match [`FILE_MAGIC`].
    BadMagic,
    /// Format version did not match [`FILE_VERSION`].
    UnsupportedVersion,
    /// Payload ended early or contained unexpected trailing bytes.
    Truncated,
    /// Build identity bytes were not valid UTF-8.
    InvalidUtf8,
    /// Decoded build identity did not match the active binary build.
    BuildMismatch,
}

impl TryFrom<KeptFileSchema> for Kept {
    type Error = KeptFileSchemaError;

    fn try_from(schema: KeptFileSchema) -> Result<Self, Self::Error> {
        let mut scopes = schema.scopes;
        if scopes.len() > MAX_KEPT_SCOPES {
            let excess = scopes.len() - MAX_KEPT_SCOPES;
            let _drained = scopes.drain(..excess);
        }
        Ok(Self { scopes })
    }
}

/// Encodes `kept` under `build` into the checksummed binary wire format.
#[must_use = "use the encoded cache bytes for persistence or comparison"]
pub(super) fn encode_file_schema(build: &BuildIdentity, kept: &Kept) -> CacheFileBytesSchema {
    let mut body = Vec::new();
    body.extend_from_slice(FILE_MAGIC);
    body.extend_from_slice(&FILE_VERSION.to_le_bytes());
    let build_bytes = build.0.as_bytes();
    push_len(&mut body, build_bytes.len());
    body.extend_from_slice(build_bytes);

    let start = kept.scopes.len().saturating_sub(MAX_KEPT_SCOPES);
    let retained = kept.scopes.get(start..).unwrap_or_default();
    push_len(&mut body, retained.len());
    for entry in retained {
        body.extend_from_slice(&entry.key.0);
        push_len(&mut body, entry.scope.whole.0.len());
        body.extend_from_slice(&entry.scope.whole.0);
        push_len(&mut body, entry.scope.files.len());
        for (file_key, file_record) in &entry.scope.files {
            body.extend_from_slice(&file_key.0);
            push_len(&mut body, file_record.0.len());
            body.extend_from_slice(&file_record.0);
        }
    }

    let digest = blake3::hash(&body);
    let mut out = Vec::with_capacity(CHECKSUM_BYTES + body.len());
    out.extend_from_slice(digest.as_bytes());
    out.extend_from_slice(&body);
    CacheFileBytesSchema(out)
}

/// Decodes checksummed wire bytes and verifies `expected_build`.
///
/// # Errors
///
/// Returns [`KeptFileSchemaError`] if checksum, magic, version, UTF-8, framing, or build identity
/// validation fails.
pub(super) fn decode_file_schema(
    raw: &CacheFileBytesSchema,
    expected_build: &BuildIdentity,
) -> Result<KeptFileSchema, KeptFileSchemaError> {
    let bytes = raw.0.as_slice();
    let Some((checksum, body)) = bytes.split_at_checked(CHECKSUM_BYTES) else {
        return Err(KeptFileSchemaError::TooShort);
    };
    let actual_digest = blake3::hash(body);
    if actual_digest.as_bytes() != checksum {
        return Err(KeptFileSchemaError::ChecksumMismatch);
    }

    let Some((magic, mut cursor)) = body.split_at_checked(FILE_MAGIC.len()) else {
        return Err(KeptFileSchemaError::TooShort);
    };
    if magic != FILE_MAGIC {
        return Err(KeptFileSchemaError::BadMagic);
    }

    let version = take_u32(&mut cursor)?;
    if version != FILE_VERSION {
        return Err(KeptFileSchemaError::UnsupportedVersion);
    }

    let build_len = take_len(&mut cursor)?;
    let build_slice = take_slice(&mut cursor, build_len)?;
    let build_str =
        std::str::from_utf8(build_slice).map_err(|_utf8| KeptFileSchemaError::InvalidUtf8)?;
    let build = BuildIdentity::from(build_str);
    if &build != expected_build {
        return Err(KeptFileSchemaError::BuildMismatch);
    }

    let scope_count = take_len(&mut cursor)?;
    let mut scopes = Vec::with_capacity(scope_count.min(MAX_KEPT_SCOPES));
    for _index in 0_usize..scope_count {
        let key = take_key(&mut cursor)?;
        let whole_len = take_len(&mut cursor)?;
        let whole_bytes = take_slice(&mut cursor, whole_len)?;
        let file_count = take_len(&mut cursor)?;
        let mut files = BTreeMap::new();
        for _file_index in 0_usize..file_count {
            let file_key = take_key(&mut cursor)?;
            let record_len = take_len(&mut cursor)?;
            let record_bytes = take_slice(&mut cursor, record_len)?;
            let _prev = files.insert(file_key, KeptRecord::from(record_bytes.to_vec()));
        }
        scopes.push(KeptEntry {
            key,
            scope: KeptScope {
                whole: KeptRecord::from(whole_bytes.to_vec()),
                files,
            },
        });
    }

    if !cursor.is_empty() {
        return Err(KeptFileSchemaError::Truncated);
    }

    Ok(KeptFileSchema { build, scopes })
}

/// Appends `length` encoded as an 8-byte little-endian unsigned integer.
fn push_len(out: &mut Vec<u8>, length: usize) {
    let encoded = u64::try_from(length).unwrap_or(u64::MAX);
    out.extend_from_slice(&encoded.to_le_bytes());
}

/// Reads a 4-byte little-endian `u32` from `cursor`.
fn take_u32(cursor: &mut &[u8]) -> Result<u32, KeptFileSchemaError> {
    let Some((head, tail)) = cursor.split_at_checked(U32_BYTES) else {
        return Err(KeptFileSchemaError::Truncated);
    };
    *cursor = tail;
    let array: [u8; U32_BYTES] = head
        .try_into()
        .map_err(|_err| KeptFileSchemaError::Truncated)?;
    Ok(u32::from_le_bytes(array))
}

/// Reads an 8-byte little-endian length prefix and converts it to `usize`.
fn take_len(cursor: &mut &[u8]) -> Result<usize, KeptFileSchemaError> {
    let Some((head, tail)) = cursor.split_at_checked(U64_BYTES) else {
        return Err(KeptFileSchemaError::Truncated);
    };
    *cursor = tail;
    let array: [u8; U64_BYTES] = head
        .try_into()
        .map_err(|_err| KeptFileSchemaError::Truncated)?;
    usize::try_from(u64::from_le_bytes(array)).map_err(|_err| KeptFileSchemaError::Truncated)
}

/// Reads a fixed-size 16-byte [`KeptKey`] from `cursor`.
fn take_key(cursor: &mut &[u8]) -> Result<KeptKey, KeptFileSchemaError> {
    let bytes = take_slice(cursor, KEPT_KEY_BYTES)?;
    let array: [u8; KEPT_KEY_BYTES] = bytes
        .try_into()
        .map_err(|_err| KeptFileSchemaError::Truncated)?;
    Ok(KeptKey(array))
}

/// Reads `length` bytes from `cursor`, returning [`KeptFileSchemaError::Truncated`] past the end.
fn take_slice<'a>(cursor: &mut &'a [u8], length: usize) -> Result<&'a [u8], KeptFileSchemaError> {
    let Some((head, tail)) = cursor.split_at_checked(length) else {
        return Err(KeptFileSchemaError::Truncated);
    };
    *cursor = tail;
    Ok(head)
}
