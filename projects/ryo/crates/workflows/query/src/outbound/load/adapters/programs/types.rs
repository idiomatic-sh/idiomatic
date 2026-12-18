//! Adapter-local data types for `.ryopack` framing, encoding, and decoding.

use crate::outbound::load::types::{
    LoadOutcome, PackBuildIdentity, PackCacheDirectory, PackGroupKey,
};
use blake3::Hash;
use ryo_programs::load::types::{LoadedRules, Programs};

/// Lowercase 64-character hex filename stem derived from a [`PackGroupKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PackFileName(pub(super) String);

impl From<PackGroupKey> for PackFileName {
    fn from(key: PackGroupKey) -> Self {
        Self(Hash::from_bytes(key.0).to_hex().to_string())
    }
}

/// Borrowed raw on-disk `.ryopack` frame bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PackFrameBytes<'a>(pub(super) &'a [u8]);

/// A pack persists the catalog's logical calls and the prepared graph's physical calls separately.
#[derive(Clone, Copy)]
pub(super) enum CallPool {
    /// Physical calls referenced by the prepared nodes.
    Prepared,
    /// Logical calls referenced by admitted rules.
    Catalog,
}

/// Resolved on-disk cache location and build identity captured once at adapter construction.
#[derive(Debug)]
pub(super) struct ResolvedPackCache {
    /// Root cache directory whose `packs/` subdirectory stores `.ryopack` files.
    pub(super) directory: PackCacheDirectory,
    /// Resolved binary build identity scoping cached packs.
    pub(super) build: PackBuildIdentity,
}

/// Compiled rules and cache lookup outcome for one load group.
pub(super) struct ResolvedGroup {
    /// Compiled or restored rules for the group.
    pub(super) loaded: LoadedRules,
    /// Cache hit/miss outcome recorded when on-disk caching is active.
    pub(super) outcome: Option<LoadOutcome>,
}

/// Result of attempting to load a cached group from disk before compilation.
pub(super) enum DiskCacheProbe {
    /// Valid cached programs decoded from disk.
    Hit(Programs),
    /// Missing or unreadable pack file; compile normally.
    Absent,
    /// Corrupt, incompatible, or invalid pack file on disk; remove if recompilation fails to overwrite.
    Corrupt,
}

/// Why a `.ryopack` binary payload failed decoding before domain restoration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PackDecodeFault {
    /// Encoded payload failed to deserialize or left trailing unconsumed bytes.
    InvalidPayload,
    /// Deserialized payload failed domain validation (`Relation`, ordinal overflow, etc.).
    InvalidDomain,
}

/// One fixed-width version label in a rule-pack cache address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VersionLabel(pub(super) [u8; super::constants::VERSION_BYTES]);

/// Stable version labels shared by compatible roots. A byte-incompatible codec must
/// choose a distinct label so its files never evict another format at the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PackVersion {
    /// Outer envelope layout. The build identity scopes domain semantics.
    pub(super) frame: VersionLabel,
    /// Encoded snapshot layout.
    pub(super) payload: VersionLabel,
}
