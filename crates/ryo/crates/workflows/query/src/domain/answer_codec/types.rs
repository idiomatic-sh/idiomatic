//! Plain data types for framed answer payloads and BLAKE3 scope/file keys.

use super::constants::{CONTENT_DIGEST_BYTES, DIGEST_KEY_BYTES};
use crate::domain::decode::types::{EmittedRow, Skipped, Unknown};
use ryo_language::FilePath;

/// Raw 16-byte BLAKE3 key digest derived for a request scope or file version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DigestKey(pub [u8; DIGEST_KEY_BYTES]);

/// Full 32-byte BLAKE3 digest of a file's bytes or a module catalog's contents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentDigest(pub [u8; CONTENT_DIGEST_BYTES]);

/// Unread file pair stored in a framed scope payload without importing outbound types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadRecord {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Original failure wording.
    pub reason: String,
}

/// Complete replayable payload stored for one request scope or single file record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScopePayload {
    /// Decoded emitted rows.
    pub rows: Vec<EmittedRow>,
    /// Skipped rule/file pairs.
    pub skipped: Vec<Skipped>,
    /// Partial-evidence unknowns.
    pub unknowns: Vec<Unknown>,
    /// Unread files and their original failure reasons.
    pub unread: Vec<UnreadRecord>,
}

/// One framed file entry included in a request scope key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileKeySeed {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Full native permission mode tag/bits.
    pub mode_bits: u32,
    /// Executable flag (`0` = not executable, `1` = executable, `2` = unknown/unsupported).
    pub executable_tag: u8,
    /// Content digest of the file's effective bytes.
    pub content: ContentDigest,
}

/// Complete pure inputs framed to derive a deterministic scope key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScopeKeySeed {
    /// Ordered linked language `(name, build, configuration)` triples.
    pub languages: Vec<(String, String, String)>,
    /// Active source language spelling.
    pub source_language: String,
    /// Request root string.
    pub root: String,
    /// Ordered rule `(id, root_id, root_text, module_digest_hex, params_digest_hex)` tuples.
    pub rules: Vec<(String, String, String, ContentDigest, ContentDigest)>,
    /// Ordered file glob spellings.
    pub globs: Vec<String>,
    /// Ordered effective file versions participating in this scope.
    pub files: Vec<FileKeySeed>,
}
