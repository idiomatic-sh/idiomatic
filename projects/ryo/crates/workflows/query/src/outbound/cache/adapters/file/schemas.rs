//! Wire schema and checked conversions for on-disk `findings.bin`.

use super::constants::{
    CACHE_FILE_HEADER, CACHE_FILE_MAGIC, CHECKSUM_BYTES, CORRUPT_CHECKSUM_MESSAGE,
    CORRUPT_HEADER_MESSAGE, CORRUPT_TOO_SHORT_MESSAGE, CORRUPT_TRUNCATED_MESSAGE,
    CORRUPT_UTF8_MESSAGE, U64_BYTES,
};
use super::types::ExistingStoreDecode;
use crate::outbound::cache::constants::{KEPT_KEY_BYTES, MAX_KEPT_SCOPES};
use crate::outbound::cache::types::{
    BuildIdentity, CacheFailure, Kept, KeptEntry, KeptKey, KeptRecord, KeptScope, RecordBytes,
    RecordWriter,
};

/// Non-bare byte length wrapper for schema framing helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LengthSchema(usize);

/// Borrowed cursor slice advancing across wire payload bytes.
#[derive(Clone, Copy, Debug)]
struct CursorSchema<'a>(&'a [u8]);

/// Encoded on-disk byte buffer for `findings.bin`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CacheFileBytesSchema(KeptRecord);

/// Decoded wire contents of `findings.bin` before domain cap validation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct KeptFileSchema {
    /// Build identity header read from the file.
    build: BuildIdentity,
    /// Ordered scopes decoded from the payload.
    scopes: Vec<KeptEntry>,
}

/// Why an on-disk findings file was rejected as corrupt or incompatible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeptFileSchemaError {
    /// File shorter than the checksum plus header.
    TooShort,
    /// Leading `blake3` checksum did not match the body bytes.
    ChecksumMismatch,
    /// Body header bytes did not match [`CACHE_FILE_HEADER`].
    InvalidHeader,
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
        drop(schema.build);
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
pub(super) fn encode_file_bytes(build: &BuildIdentity, kept: &Kept) -> KeptRecord {
    encode_file_schema(build, kept).0
}

/// Decodes checksummed wire bytes, verifying `expected_build`, into a capped [`Kept`].
///
/// # Errors
///
/// Returns [`KeptFileSchemaError`] if checksum, UTF-8, framing, or build identity checks fail.
pub(super) fn decode_file_bytes(
    raw: RecordBytes<'_>,
    expected_build: &BuildIdentity,
) -> Result<Kept, KeptFileSchemaError> {
    let schema = decode_file_schema(
        &CacheFileBytesSchema(KeptRecord::from(raw.0.to_vec())),
        expected_build,
    )?;
    Kept::try_from(schema)
}

/// Decodes an existing on-disk `findings.bin` into a domain [`ExistingStoreDecode`], confining
/// wire schema error variants inside `schemas.rs`.
#[must_use = "handle corrupt vs build-mismatch store outcomes explicitly"]
pub(super) fn decode_existing_store(
    raw: RecordBytes<'_>,
    expected_build: &BuildIdentity,
) -> ExistingStoreDecode {
    match decode_file_bytes(raw, expected_build) {
        Ok(kept) => ExistingStoreDecode::Valid(kept),
        Err(KeptFileSchemaError::BuildMismatch) => ExistingStoreDecode::OtherBuild,
        Err(KeptFileSchemaError::TooShort) => {
            ExistingStoreDecode::Corrupt(CacheFailure::from(CORRUPT_TOO_SHORT_MESSAGE))
        }
        Err(KeptFileSchemaError::ChecksumMismatch) => {
            ExistingStoreDecode::Corrupt(CacheFailure::from(CORRUPT_CHECKSUM_MESSAGE))
        }
        Err(KeptFileSchemaError::InvalidHeader) => {
            if raw
                .0
                .split_at_checked(CHECKSUM_BYTES)
                .is_some_and(|(_checksum, tail)| {
                    tail.len() >= CACHE_FILE_HEADER.len() && tail.starts_with(&CACHE_FILE_MAGIC)
                })
            {
                ExistingStoreDecode::OtherBuild
            } else {
                ExistingStoreDecode::Corrupt(CacheFailure::from(CORRUPT_HEADER_MESSAGE))
            }
        }
        Err(KeptFileSchemaError::Truncated) => {
            ExistingStoreDecode::Corrupt(CacheFailure::from(CORRUPT_TRUNCATED_MESSAGE))
        }
        Err(KeptFileSchemaError::InvalidUtf8) => {
            ExistingStoreDecode::Corrupt(CacheFailure::from(CORRUPT_UTF8_MESSAGE))
        }
    }
}

/// Encodes `kept` under `build` into [`CacheFileBytesSchema`].
#[must_use = "use the encoded cache bytes for persistence or comparison"]
fn encode_file_schema(build: &BuildIdentity, kept: &Kept) -> CacheFileBytesSchema {
    let mut body = RecordWriter::default();
    body.0.extend_from_slice(&CACHE_FILE_HEADER);

    let build_bytes = build.0.as_bytes();
    push_len(&mut body, LengthSchema(build_bytes.len()));
    body.0.extend_from_slice(build_bytes);

    let start = kept.scopes.len().saturating_sub(MAX_KEPT_SCOPES);
    let retained = kept.scopes.get(start..).unwrap_or_default();
    push_len(&mut body, LengthSchema(retained.len()));
    for entry in retained {
        body.0.extend_from_slice(&entry.key.0);
        push_len(&mut body, LengthSchema(entry.scope.whole.0.len()));
        body.0.extend_from_slice(&entry.scope.whole.0);
    }

    let digest = blake3::hash(&body.0);
    let mut out = Vec::with_capacity(CHECKSUM_BYTES + body.0.len());
    out.extend_from_slice(digest.as_bytes());
    out.extend_from_slice(&body.0);
    CacheFileBytesSchema(KeptRecord::from(out))
}

/// Decodes checksummed wire bytes and verifies `expected_build`.
fn decode_file_schema(
    raw: &CacheFileBytesSchema,
    expected_build: &BuildIdentity,
) -> Result<KeptFileSchema, KeptFileSchemaError> {
    let bytes = raw.0.as_ref();
    let Some((checksum, tail)) = bytes.split_at_checked(CHECKSUM_BYTES) else {
        return Err(KeptFileSchemaError::TooShort);
    };
    let actual_digest = blake3::hash(tail);
    if actual_digest.as_bytes() != checksum {
        return Err(KeptFileSchemaError::ChecksumMismatch);
    }
    let mut cursor = CursorSchema(tail);

    let header = take_slice(&mut cursor, LengthSchema(CACHE_FILE_HEADER.len()))?;
    if header.0 != CACHE_FILE_HEADER {
        return Err(KeptFileSchemaError::InvalidHeader);
    }

    let build_len = take_len(&mut cursor)?;
    let build_slice = take_slice(&mut cursor, build_len)?;
    let build_str =
        std::str::from_utf8(build_slice.0).map_err(|_utf8| KeptFileSchemaError::InvalidUtf8)?;
    let build = BuildIdentity::from(build_str);
    let scope_count = take_len(&mut cursor)?;
    let mut scopes = Vec::with_capacity(scope_count.0.min(MAX_KEPT_SCOPES));
    for _index in 0_usize..scope_count.0 {
        let key = take_key(&mut cursor)?;
        let whole_len = take_len(&mut cursor)?;
        let whole_bytes = take_slice(&mut cursor, whole_len)?;
        scopes.push(KeptEntry {
            key,
            scope: KeptScope {
                whole: KeptRecord::from(whole_bytes.0.to_vec()),
            },
        });
    }

    if !cursor.0.is_empty() {
        return Err(KeptFileSchemaError::Truncated);
    }
    // A build mismatch permits replacement, so first validate the entire frame.
    if &build != expected_build {
        return Err(KeptFileSchemaError::BuildMismatch);
    }

    Ok(KeptFileSchema { build, scopes })
}

/// Appends `length` encoded as an 8-byte little-endian unsigned integer.
fn push_len(out: &mut RecordWriter, length: LengthSchema) {
    let encoded = u64::try_from(length.0).unwrap_or(u64::MAX);
    out.0.extend_from_slice(&encoded.to_le_bytes());
}

/// Reads an 8-byte little-endian length prefix and converts it to [`LengthSchema`].
fn take_len(cursor: &mut CursorSchema<'_>) -> Result<LengthSchema, KeptFileSchemaError> {
    let Some((head, tail)) = cursor.0.split_at_checked(U64_BYTES) else {
        return Err(KeptFileSchemaError::Truncated);
    };
    cursor.0 = tail;
    let array: [u8; U64_BYTES] = head
        .try_into()
        .map_err(|_err| KeptFileSchemaError::Truncated)?;
    let raw = usize::try_from(u64::from_le_bytes(array))
        .map_err(|_err| KeptFileSchemaError::Truncated)?;
    Ok(LengthSchema(raw))
}

/// Reads a fixed-size 16-byte [`KeptKey`] from `cursor`.
fn take_key(cursor: &mut CursorSchema<'_>) -> Result<KeptKey, KeptFileSchemaError> {
    let bytes = take_slice(cursor, LengthSchema(KEPT_KEY_BYTES))?;
    let array: [u8; KEPT_KEY_BYTES] = bytes
        .0
        .try_into()
        .map_err(|_err| KeptFileSchemaError::Truncated)?;
    Ok(KeptKey(array))
}

/// Reads `length` bytes from `cursor`, returning [`KeptFileSchemaError::Truncated`] past the end.
fn take_slice<'a>(
    cursor: &mut CursorSchema<'a>,
    length: LengthSchema,
) -> Result<RecordBytes<'a>, KeptFileSchemaError> {
    let Some((head, tail)) = cursor.0.split_at_checked(length.0) else {
        return Err(KeptFileSchemaError::Truncated);
    };
    cursor.0 = tail;
    Ok(RecordBytes(head))
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
