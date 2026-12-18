//! Postcard wire envelope and `blake3` integrity checksum schema for persisted `.ryopack` files.

use crate::outbound::load::types::{LoadGroupKey, LoadPackBytes, LoadPackFault};
use serde::{Deserialize, Serialize};

/// Byte length of the leading `blake3` integrity digest on every persisted `.ryopack` file.
const CHECKSUM_BYTES: usize = 32;

/// Postcard wire container borrowing a versioned `.ryopack` frame body without copying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CompiledPackSchema<'a> {
    /// Versioned header and binary program payload bytes.
    #[serde(borrow)]
    body: &'a [u8],
}

/// Raw checksummed on-disk bytes read from a `.ryopack` file before validation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ChecksummedPackSchema(LoadPackBytes);

impl TryFrom<ChecksummedPackSchema> for LoadPackBytes {
    type Error = LoadPackFault;

    fn try_from(schema: ChecksummedPackSchema) -> Result<Self, Self::Error> {
        let Some((checksum, envelope)) = schema.0.0.split_at_checked(CHECKSUM_BYTES) else {
            return Err(LoadPackFault::TooShort);
        };
        if blake3::hash(envelope).as_bytes().as_slice() != checksum {
            return Err(LoadPackFault::ChecksumMismatch);
        }
        let (decoded, trailing) = postcard::take_from_bytes::<CompiledPackSchema<'_>>(envelope)
            .map_err(|_err| LoadPackFault::InvalidPayload)?;
        if !trailing.is_empty() {
            return Err(LoadPackFault::InvalidPayload);
        }
        Ok(Self(decoded.body.to_vec()))
    }
}

/// Hashes canonical group key bytes into a 32-byte `blake3` [`LoadGroupKey`].
pub(super) fn hash_canonical_key(canonical: &[u8]) -> LoadGroupKey {
    LoadGroupKey(*blake3::hash(canonical).as_bytes())
}

/// Wraps an encoded `.ryopack` frame body in a postcard envelope with a leading `blake3` checksum.
///
/// # Errors
///
/// Returns [`LoadPackFault::InvalidPayload`] if postcard serialization fails.
pub(super) fn seal_pack(body: &LoadPackBytes) -> Result<LoadPackBytes, LoadPackFault> {
    let envelope = postcard::to_allocvec(&CompiledPackSchema {
        body: body.0.as_slice(),
    })
    .map_err(|_err| LoadPackFault::InvalidPayload)?;
    let digest = blake3::hash(envelope.as_slice());
    let mut sealed = Vec::with_capacity(CHECKSUM_BYTES + envelope.len());
    sealed.extend_from_slice(digest.as_bytes());
    sealed.extend_from_slice(envelope.as_slice());
    Ok(LoadPackBytes(sealed))
}

/// Verifies the leading `blake3` checksum and unwraps the postcard envelope into the inner frame.
///
/// # Errors
///
/// Returns [`LoadPackFault`] on short input, checksum mismatch, corrupt postcard, or trailing bytes.
pub(super) fn open_pack(raw: LoadPackBytes) -> Result<LoadPackBytes, LoadPackFault> {
    LoadPackBytes::try_from(ChecksummedPackSchema(raw))
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
