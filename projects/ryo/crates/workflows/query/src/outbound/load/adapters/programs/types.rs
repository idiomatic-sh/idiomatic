//! Adapter-local data types for `.ryopack` framing, encoding, and decoding.

use super::constants::GROUP_KEY_BYTES;
use crate::outbound::load::types::{PackBuildIdentity, PackCacheDirectory};

/// Canonical 32-byte `blake3` key uniquely identifying one `(BuildIdentity, LoadGroup)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PackGroupKey(pub [u8; GROUP_KEY_BYTES]);

/// Lowercase 64-character hex filename stem derived from a [`PackGroupKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackFileName(pub String);

impl From<PackGroupKey> for PackFileName {
    fn from(key: PackGroupKey) -> Self {
        Self(blake3::Hash::from_bytes(key.0).to_hex().to_string())
    }
}

/// Borrowed raw on-disk `.ryopack` frame bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PackFrameBytes<'a>(pub &'a [u8]);

/// Owned encoded `.ryopack` frame bytes ready for atomic persistence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EncodedPack(pub Vec<u8>);

/// A pack persists the catalog's logical calls and the prepared graph's physical calls separately.
#[derive(Clone, Copy)]
pub(crate) enum CallPool {
    /// Physical calls referenced by the prepared nodes.
    Prepared,
    /// Logical calls referenced by admitted rules.
    Catalog,
}

/// Active on-disk pack cache state resolved once at adapter construction.
#[derive(Debug)]
pub(crate) struct PackCacheState<K, E> {
    /// Reads cached snapshots and writes them on cache misses.
    pub codec: E,
    /// Computes addresses for this cache.
    pub keys: K,
    /// Root cache directory whose `packs/` subdirectory stores `.ryopack` files.
    pub directory: PackCacheDirectory,
    /// Resolved binary build identity scoping cached packs.
    pub build: PackBuildIdentity,
}

/// Why a `.ryopack` binary payload failed decoding before domain restoration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PackDecodeFault {
    /// Encoded payload failed to deserialize or left trailing unconsumed bytes.
    InvalidPayload,
    /// Deserialized payload failed domain validation (`Relation`, ordinal overflow, etc.).
    InvalidDomain,
}
