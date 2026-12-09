//! Plain data types crossing the `cache` port boundary.

use super::constants::{
    CACHE_EMPTY_OUTCOME, CACHE_KEEP_ENCODE_POINT, CACHE_KEEP_IO_POINT, CACHE_KEEP_POINT,
    CACHE_LOADED_OUTCOME, CACHE_READ_DECODE_POINT, CACHE_READ_IO_POINT, CACHE_READ_POINT,
    CACHE_REFUSED_OUTCOME, CACHE_SCOPES_COUNT, CACHE_UNCHANGED_OUTCOME, CACHE_WRITTEN_OUTCOME,
    KEPT_KEY_BYTES, RECORD_TRUNCATED_MESSAGE,
};
use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::path::{Path, PathBuf};

/// A 16-byte digest key identifying a cached scope or file record.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeptKey(pub [u8; KEPT_KEY_BYTES]);

impl From<[u8; KEPT_KEY_BYTES]> for KeptKey {
    fn from(bytes: [u8; KEPT_KEY_BYTES]) -> Self {
        Self(bytes)
    }
}

impl From<KeptKey> for [u8; KEPT_KEY_BYTES] {
    fn from(key: KeptKey) -> Self {
        key.0
    }
}

impl AsRef<[u8]> for KeptKey {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Opaque framed bytes kept for a whole request or a single file.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeptRecord(pub Box<[u8]>);

impl From<Vec<u8>> for KeptRecord {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes.into_boxed_slice())
    }
}

impl From<Box<[u8]>> for KeptRecord {
    fn from(bytes: Box<[u8]>) -> Self {
        Self(bytes)
    }
}

impl AsRef<[u8]> for KeptRecord {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// One borrowed byte slice framed into a key digest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyField<'a>(pub &'a [u8]);

impl<'a> From<&'a [u8]> for KeyField<'a> {
    fn from(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }
}

impl AsRef<[u8]> for KeyField<'_> {
    fn as_ref(&self) -> &[u8] {
        self.0
    }
}

/// One borrowed byte slice framed inside a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordBytes<'a>(pub &'a [u8]);

impl<'a> From<&'a [u8]> for RecordBytes<'a> {
    fn from(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }
}

impl AsRef<[u8]> for RecordBytes<'_> {
    fn as_ref(&self) -> &[u8] {
        self.0
    }
}

/// One 64-bit little-endian integer field within a record.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct RecordNumber(pub u64);

impl From<u64> for RecordNumber {
    fn from(number: u64) -> Self {
        Self(number)
    }
}

impl From<RecordNumber> for u64 {
    fn from(number: RecordNumber) -> Self {
        number.0
    }
}

/// One discriminant byte written or read in a record frame.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct RecordTag(pub u8);

impl From<u8> for RecordTag {
    fn from(tag: u8) -> Self {
        Self(tag)
    }
}

impl From<RecordTag> for u8 {
    fn from(tag: RecordTag) -> Self {
        tag.0
    }
}

/// Current byte offset within a [`RecordReader`].
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct RecordOffset(pub usize);

impl From<usize> for RecordOffset {
    fn from(offset: usize) -> Self {
        Self(offset)
    }
}

impl From<RecordOffset> for usize {
    fn from(offset: RecordOffset) -> Self {
        offset.0
    }
}

/// Signal that a record ended before a requested field could be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordTruncated;

impl Display for RecordTruncated {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(RECORD_TRUNCATED_MESSAGE)
    }
}

/// Accumulator buffer for length-prefixed key fields prior to hashing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyWriter(pub Vec<u8>);

impl From<Vec<u8>> for KeyWriter {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl AsRef<[u8]> for KeyWriter {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Accumulator buffer for length-prefixed record fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordWriter(pub Vec<u8>);

impl From<Vec<u8>> for RecordWriter {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl AsRef<[u8]> for RecordWriter {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Borrowed cursor reading framed fields from a [`KeptRecord`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordReader<'r> {
    /// Underlying record payload bytes.
    pub bytes: RecordBytes<'r>,
    /// Current byte offset inside `bytes`.
    pub offset: RecordOffset,
}

/// Findings kept for one request scope: whole-request record plus per-file records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptScope {
    /// Whole-request record covering cross-file answers.
    pub whole: KeptRecord,
    /// Per-file records indexed by each file's digest key.
    pub files: BTreeMap<KeptKey, KeptRecord>,
}

/// One keyed request scope entry within a [`Kept`] snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptEntry {
    /// Scope key identifying the request configuration and inventory.
    pub key: KeptKey,
    /// Whole-request and per-file records retained under `key`.
    pub scope: KeptScope,
}

/// Whole cache snapshot as a plain value: retained scopes ordered least recent first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// Retained scopes ordered from oldest to newest.
    pub scopes: Vec<KeptEntry>,
}

/// Result of looking up a scope key in a [`Kept`] snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeLookup<'k> {
    /// Matching retained scope.
    Found(&'k KeptScope),
    /// No scope retained under the requested key.
    Missing,
}

/// Ordering convention for iterating or persisting retained scopes.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScopeOrder {
    /// Least recent scope first, most recent scope last.
    OldestFirst,
    /// Most recent scope first, least recent scope last.
    NewestFirst,
}

/// Root directory containing the `.ryo_cache/findings.bin` file store.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct CacheDirectory(pub PathBuf);

impl From<PathBuf> for CacheDirectory {
    fn from(path: PathBuf) -> Self {
        Self(path)
    }
}

impl AsRef<Path> for CacheDirectory {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

/// Human-readable diagnostic text describing a cache I/O or identity failure.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct CacheFailure(pub Box<str>);

impl From<String> for CacheFailure {
    fn from(message: String) -> Self {
        Self(message.into_boxed_str())
    }
}

impl From<&str> for CacheFailure {
    fn from(message: &str) -> Self {
        Self(Box::from(message))
    }
}

impl AsRef<str> for CacheFailure {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Display for CacheFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// Build identity string scoping on-disk cache entries to one compiled binary.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct BuildIdentity(pub Box<str>);

impl From<String> for BuildIdentity {
    fn from(identity: String) -> Self {
        Self(identity.into_boxed_str())
    }
}

impl From<&str> for BuildIdentity {
    fn from(identity: &str) -> Self {
        Self(Box::from(identity))
    }
}

impl AsRef<str> for BuildIdentity {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Display for BuildIdentity {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// How the file cache adapter obtains its binary build identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheBuild {
    /// Identify the running executable once via `object` build-id or binary digest.
    Running,
    /// Use an explicit build identity provided by the caller or edge.
    Explicit(BuildIdentity),
    /// Report a pre-recorded build identification failure on every store call.
    Unavailable(CacheFailure),
}

/// Configuration specifying where the file cache lives and which build owns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheLocation {
    /// Directory hosting `findings.bin`.
    pub directory: CacheDirectory,
    /// Build identity policy gating reuse across binaries.
    pub build: CacheBuild,
}

/// Positional index identifying a request slot within a runnable batch.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScopeIndex(pub usize);

impl From<usize> for ScopeIndex {
    fn from(index: usize) -> Self {
        Self(index)
    }
}

impl From<ScopeIndex> for usize {
    fn from(index: ScopeIndex) -> Self {
        index.0
    }
}

/// Measuring points recorded by `cache` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CachePoint {
    /// One [`super::interface::CachePort::read`] invocation.
    Read,
    /// Reading raw bytes from `.ryo_cache/findings.bin`.
    ReadIo,
    /// Decoding on-disk bytes into [`Kept`].
    ReadDecode,
    /// One [`super::interface::CachePort::keep`] invocation.
    Keep,
    /// Encoding merged scopes into on-disk bytes.
    KeepEncode,
    /// Writing, syncing, and atomically persisting the temporary file.
    KeepIo,
}

impl From<CachePoint> for PointName {
    fn from(point: CachePoint) -> Self {
        match point {
            CachePoint::Read => const { point_literal(CACHE_READ_POINT) },
            CachePoint::ReadIo => const { point_literal(CACHE_READ_IO_POINT) },
            CachePoint::ReadDecode => const { point_literal(CACHE_READ_DECODE_POINT) },
            CachePoint::Keep => const { point_literal(CACHE_KEEP_POINT) },
            CachePoint::KeepEncode => const { point_literal(CACHE_KEEP_ENCODE_POINT) },
            CachePoint::KeepIo => const { point_literal(CACHE_KEEP_IO_POINT) },
        }
    }
}

/// Count names recorded by `cache` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheCount {
    /// Number of scopes read or written.
    Scopes,
}

impl From<CacheCount> for CountName {
    fn from(count: CacheCount) -> Self {
        match count {
            CacheCount::Scopes => const { count_literal(CACHE_SCOPES_COUNT) },
        }
    }
}

/// Outcomes recorded by `cache` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheOutcome {
    /// A nonempty snapshot was read.
    Loaded,
    /// An empty snapshot was returned.
    Empty,
    /// Changed bytes were persisted.
    Written,
    /// Encoded bytes matched existing content so no write occurred.
    Unchanged,
    /// The operation failed with [`super::errors::CacheError`].
    Refused,
}

impl From<CacheOutcome> for OutcomeName {
    fn from(outcome: CacheOutcome) -> Self {
        match outcome {
            CacheOutcome::Loaded => const { outcome_literal(CACHE_LOADED_OUTCOME) },
            CacheOutcome::Empty => const { outcome_literal(CACHE_EMPTY_OUTCOME) },
            CacheOutcome::Written => const { outcome_literal(CACHE_WRITTEN_OUTCOME) },
            CacheOutcome::Unchanged => const { outcome_literal(CACHE_UNCHANGED_OUTCOME) },
            CacheOutcome::Refused => const { outcome_literal(CACHE_REFUSED_OUTCOME) },
        }
    }
}
