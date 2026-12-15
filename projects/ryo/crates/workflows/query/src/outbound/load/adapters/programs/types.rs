//! Adapter-local data types for `.ryopack` framing, encoding, and decoding.
use super::constants::GROUP_KEY_BYTES;
use crate::outbound::load::types::{PackBuildIdentity, PackCacheDirectory};
use blake3::Hash;

/// Canonical 32-byte `blake3` key uniquely identifying one `(BuildIdentity, LoadGroup)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PackGroupKey(pub [u8; GROUP_KEY_BYTES]);

/// Lowercase 64-character hex filename stem derived from a [`PackGroupKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackFileName(pub String);

impl From<PackGroupKey> for PackFileName {
    fn from(key: PackGroupKey) -> Self {
        Self(Hash::from_bytes(key.0).to_hex().to_string())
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

/// Why an on-disk `.ryopack` frame was rejected as corrupt, incompatible, or invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::outbound::load) enum PackFrameFault {
    /// One relation ordinal was not representable or did not identify the original relation.
    InvalidOrdinal,
    /// A group with refusals cannot be persisted.
    SnapshotRefused,
    /// File was shorter than the leading checksum.
    TooShort,
    /// Leading `blake3` digest did not match the body bytes.
    ChecksumMismatch,
    /// Magic header did not match the selected envelope.
    InvalidHeader,
    /// Header length prefix, slice, or group key was truncated.
    Truncated,
    /// Embedded build identity bytes were not valid UTF-8.
    InvalidUtf8,
    /// Embedded build identity did not match the active binary.
    BuildMismatch,
    /// Embedded group key did not match the requested `LoadGroup`.
    KeyMismatch,
    /// Payload serialization or decoding failed, or trailing bytes remained.
    InvalidPayload,
    /// Deserialized snapshot failed domain validation (`restore_programs`).
    InvalidDomain,
}

/// Primitive wire operations and operator values shared by the three leaf codecs.
#[derive(Clone, Debug)]
pub(in crate::outbound::load) struct CodecPrimitives<W, O> {
    /// Binary representation and checked cursor operations.
    pub(in crate::outbound::load) wire: W,
    /// Primitive operator values in the same binary format.
    pub(in crate::outbound::load) operators: O,
}

/// One fixed-width version label in a rule-pack cache address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::outbound::load) struct VersionLabel(pub [u8; super::constants::VERSION_BYTES]);

/// Stable version labels shared by compatible roots. A byte-incompatible codec must
/// choose a distinct label so its files never evict another format at the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::outbound::load) struct PackVersion {
    /// Outer envelope layout. The build identity scopes domain semantics.
    pub frame: VersionLabel,
    /// Encoded snapshot layout.
    pub payload: VersionLabel,
}

/// Checksummed postcard frame selected for v1 cache entries.
#[derive(Clone, Copy, Debug)]
pub(in crate::outbound::load) struct PostcardEnvelope;
