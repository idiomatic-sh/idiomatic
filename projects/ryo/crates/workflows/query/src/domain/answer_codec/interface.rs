//! Contract for pure binary framing of cached scope/file answer payloads and deterministic key
//! derivation.

use super::errors::AnswerCodecError;
#[cfg(test)]
use super::types::FileKeySeed;
use super::types::{
    ContentDigest, DigestKey, EncodedPayload, EncodedSlice, ScopeKeySeed, ScopePayload,
};

/// Pure framing and deterministic digest derivation for cached query answers and scopes.
pub(crate) trait AnswerCodecServicePort: Send + Sync {
    /// Encodes a complete [`ScopePayload`] into a self-contained deterministic byte payload.
    fn encode_payload(&self, payload: &ScopePayload) -> EncodedPayload;

    /// Decodes a [`ScopePayload`] previously produced by [`Self::encode_payload`].
    ///
    /// # Errors
    ///
    /// Returns [`AnswerCodecError`] if the byte buffer is truncated, has an invalid header or
    /// version, contains invalid discriminant tags, invalid UTF-8, an invalid rule identifier, or
    /// leftover trailing bytes.
    fn decode_payload(&self, bytes: EncodedSlice<'_>) -> Result<ScopePayload, AnswerCodecError>;

    /// Computes a full 32-byte deterministic content digest of `bytes`.
    fn digest_bytes(&self, bytes: EncodedSlice<'_>) -> ContentDigest;

    /// Derives a deterministic 16-byte file key from a [`FileKeySeed`].
    #[cfg(test)]
    fn derive_file_key(&self, seed: &FileKeySeed) -> DigestKey;

    /// Hashes a [`ScopeKeySeed`] into a deterministic 16-byte key without recording a
    /// `query.scope_key` measurement (used for secondary keys such as group admission keys).
    fn hash_scope_seed(&self, seed: &ScopeKeySeed) -> DigestKey;

    /// Derives the measured deterministic 16-byte scope key from a [`ScopeKeySeed`].
    fn derive_scope_key(&self, seed: &ScopeKeySeed) -> DigestKey;
}
