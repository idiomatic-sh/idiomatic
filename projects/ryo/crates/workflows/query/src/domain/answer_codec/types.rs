//! Plain data types for framed answer payloads and deterministic scope/file keys.
use super::constants::{CONTENT_DIGEST_BYTES, DIGEST_KEY_BYTES};
use crate::domain::decode::types::{EmittedRow, Skipped, Unknown};
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::PointName;
use ryo_language::author::types::{EntryObservation, FilePath, ProjectDependency};

/// One-byte discriminant tag read or written in a framed answer payload.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DiscriminantTag(pub u8);

impl From<u8> for DiscriminantTag {
    #[inline]
    fn from(value: u8) -> Self {
        Self(value)
    }
}

impl Display for DiscriminantTag {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Owned UTF-8 text framed into a cache key or unread record.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SeedText(pub Box<str>);

impl From<String> for SeedText {
    #[inline]
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for SeedText {
    #[inline]
    fn from(value: &str) -> Self {
        Self(Box::<str>::from(value))
    }
}

impl From<SeedText> for String {
    #[inline]
    fn from(value: SeedText) -> Self {
        value.0.into_string()
    }
}

impl AsRef<str> for SeedText {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

/// Native file mode bits hashed into a file cache key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FileModeBits(pub u32);

impl From<u32> for FileModeBits {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

/// Compact discriminant tag encoding a file's executable permission state in a file cache key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExecutableFlagTag(pub u8);

impl From<u8> for ExecutableFlagTag {
    #[inline]
    fn from(value: u8) -> Self {
        Self(value)
    }
}

/// Discriminant tag separating readable files from each read failure kind in [`FileKeySeed`].
///
/// `0` = available, `1` = missing, `2` = unreadable, `3` = unstable, `4` = too large.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ReadStateTag(pub u8);

impl From<u8> for ReadStateTag {
    #[inline]
    fn from(value: u8) -> Self {
        Self(value)
    }
}

/// Owned framed payload bytes produced by [`super::interface::AnswerCodecServicePort::encode_payload`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct EncodedPayload(pub Vec<u8>);

/// Borrowed byte slice decoded or hashed by `answer_codec`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EncodedSlice<'a>(pub &'a [u8]);

/// Raw 16-byte key digest derived for a request scope or file version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DigestKey(pub [u8; DIGEST_KEY_BYTES]);

/// Full 32-byte content digest of a file's bytes or a module catalog's contents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ContentDigest(pub [u8; CONTENT_DIGEST_BYTES]);

/// Unread file pair stored in a framed scope payload without importing outbound types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UnreadRecord {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Original failure wording.
    pub failure: SeedText,
}

/// Complete replayable payload stored for one request scope or single file record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScopePayload {
    /// Decoded emitted rows.
    pub emitted_rows: Vec<EmittedRow>,
    /// Skipped rule/file pairs.
    pub skipped_rules: Vec<Skipped>,
    /// Partial-evidence unknowns.
    pub partial_unknowns: Vec<Unknown>,
    /// Unread files and their original failure reasons.
    pub unread_files: Vec<UnreadRecord>,
    /// Disk entry observations made outside the file inventory that must still hold on cache hit.
    pub observed_entries: Vec<EntryObservation>,
    /// Consulted project dependencies (including unlisted files and fingerprints) validated on hit.
    pub consulted_dependencies: Vec<ProjectDependency>,
}

/// One framed file entry included in a request scope key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileKeySeed {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Full native permission mode bits.
    pub mode: FileModeBits,
    /// Executable state tag (`0` = not executable, `1` = executable, `2` = unknown/unsupported).
    pub executable: ExecutableFlagTag,
    /// Read outcome state tag separating available files from each failure variant.
    pub read_state: ReadStateTag,
    /// Content digest of the file's effective bytes.
    pub content: ContentDigest,
}

/// One linked language identity hashed into [`ScopeKeySeed`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScopeLanguageSeed {
    /// Registered language name.
    pub name: SeedText,
    /// Language provider build identity.
    pub build: SeedText,
    /// Parser configuration string.
    pub configuration: SeedText,
}

/// One rule identity hashed into [`ScopeKeySeed`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScopeRuleSeed {
    /// Rule identifier.
    pub id: SeedText,
    /// Root query source identifier.
    pub root_id: SeedText,
    /// Root query text.
    pub root_text: SeedText,
    /// Digest of the rule's module catalog.
    pub module_digest: ContentDigest,
    /// Digest of the rule's bound parameters and globs.
    pub params_digest: ContentDigest,
}

/// Complete pure inputs framed to derive a deterministic scope key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScopeKeySeed {
    /// Ordered linked language identities.
    pub languages: Vec<ScopeLanguageSeed>,
    /// Active source language spelling.
    pub source_language: SeedText,
    /// Request root string.
    pub root: SeedText,
    /// Ordered rule identities.
    pub rules: Vec<ScopeRuleSeed>,
    /// Ordered file glob spellings.
    pub globs: Vec<SeedText>,
    /// Ordered digests of caller-supplied host relations (schema and all cell values).
    pub hosted: Vec<ContentDigest>,
    /// Digest of project authority, given project inventory, search scope, and corpus mode.
    pub project_digest: ContentDigest,
    /// Per-rule duplicate-key retention policy tag (`0` = `OnePerKey`, `1` = `EveryRow`).
    pub row_keeping: DiscriminantTag,
    /// Unclaimed non-code file reporting policy tag (`0` = `Ignore`, `1` = `Report`).
    pub unclaimed: DiscriminantTag,
    /// Ordered effective file versions participating in this scope.
    pub files: Vec<FileKeySeed>,
}

/// Closed vocabulary for query key derivation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyPoint {
    /// Project inputs hashed into the scope seed.
    ProjectDigest,
    /// Final hash over the assembled scope seed.
    ScopeKey,
}
impl From<KeyPoint> for PointName {
    fn from(value: KeyPoint) -> Self {
        match value {
            KeyPoint::ProjectDigest => {
                const { instrumentation::point_literal(super::constants::POINT_PROJECT_DIGEST) }
            }
            KeyPoint::ScopeKey => {
                const { instrumentation::point_literal(super::constants::POINT_SCOPE_KEY) }
            }
        }
    }
}
