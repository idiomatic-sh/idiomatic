//! Adapter-local data types for `.ryopack` on-disk cache resolution and storage.

use crate::outbound::load::types::{
    LoadBuildIdentity, LoadGroupKey, LoadOutcome, PackCacheDirectory,
};
use blake3::Hash;
use ryo_programs::load::types::{LoadedRules, Programs};

/// Lowercase 64-character hex filename stem derived from a [`LoadGroupKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PackFileName(pub(super) String);

impl From<LoadGroupKey> for PackFileName {
    fn from(key: LoadGroupKey) -> Self {
        Self(Hash::from_bytes(key.0).to_hex().to_string())
    }
}

/// Borrowed raw on-disk `.ryopack` frame bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PackFrameBytes<'a>(pub(super) &'a [u8]);

/// Resolved on-disk cache location and build identity captured once at adapter construction.
#[derive(Debug)]
pub(super) struct ResolvedPackCache {
    /// Root cache directory whose `packs/` subdirectory stores `.ryopack` files.
    pub(super) directory: PackCacheDirectory,
    /// Resolved binary build identity scoping cached packs.
    pub(super) build: LoadBuildIdentity,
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

/// Compiler.
pub(super) struct Compiler<L, K> {
    /// Underlying rule-pack compilation closure.
    pub(super) loader: L,
    /// Derives the canonical cache key for one `(LoadBuildIdentity, LoadGroup)`.
    pub(super) key_of: K,
}
/// Frames.
pub(super) struct Frames<E, D> {
    /// Encodes and frames refusal-free compiled programs for persistence.
    pub(super) encode: E,
    /// Validates and decodes persisted `.ryopack` frames back into programs.
    pub(super) decode: D,
}
/// Program storage.
pub(super) struct ProgramStorage<Compiler, Frames> {
    /// Compiler.
    pub(super) compiler: Compiler,
    /// Frames.
    pub(super) frames: Frames,
}
