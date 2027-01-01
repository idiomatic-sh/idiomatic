//! Plain data types exchanged across the warm-cache outbound port.

use ryo_language::{ByteSpan, Flag, SyntaxAcceptance};
use ryo_operators::direct_match::schema::DirectHit;
use std::path::PathBuf;
use std::sync::Arc;

/// Domain-separated 32-byte fingerprint identifying one sealed program's warm cache file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheProgramDigest(pub(crate) [u8; 32]);

/// Count of compiled rules enforced during cache hit validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheRuleLimit(pub(crate) usize);

/// Count of vocabulary syntax kinds enforced during cache hit validation (`0` when unbounded).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheKindLimit(pub(crate) usize);

/// Validated hit-identity domain enforced when decoding or inserting warm-cache outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CacheDomainBounds {
    /// Number of compiled rules (`DirectHit::rule.0 < rule_count.0`).
    pub(crate) rule_count: CacheRuleLimit,
    /// Number of vocabulary syntax kinds (`DirectHit::id.kind < kind_count.0`, or `0` when unbounded).
    pub(crate) kind_count: CacheKindLimit,
}

/// Byte count capacity or estimate used across warm-cache boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheByteCount(pub(crate) u64);

/// Maximum byte size cap for a packed cache file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheFileByteCap(pub(crate) usize);

/// Maximum entry count cap for a packed cache table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheEntryCap(pub(crate) usize);

/// Maximum hit or diagnostic count cap for a single cached file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheFileHitCap(pub(crate) usize);

/// Maximum UTF-8 byte length cap for cached file paths or module names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CachePathByteCap(pub(crate) usize);

/// Hard resource and retention limits enforced during cache decoding, merging, and encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CacheLimits {
    /// Maximum serialized cache file size in bytes.
    pub(crate) file_bytes: CacheFileByteCap,
    /// Maximum retained entries stored in one cache table.
    pub(crate) entries: CacheEntryCap,
    /// Maximum hits or diagnostics permitted for a single cached file.
    pub(crate) hits_per_file: CacheFileHitCap,
    /// Maximum UTF-8 path or module length in bytes.
    pub(crate) path_bytes: CachePathByteCap,
}

/// Backing directory configuration for warm-cache persistence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CacheStorage {
    /// Warm caching is disabled.
    Disabled,
    /// Persist one packed cache file per program digest inside this directory.
    Directory(PathBuf),
}

/// Result of opening the warm cache for one batch run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CacheOpenStatus {
    /// Warm caching was disabled.
    Disabled,
    /// Warm caching was enabled and no prior cache file existed on disk.
    Created,
    /// Warm caching loaded and verified an existing cache file from disk.
    Loaded,
}

/// Repository-relative UTF-8 path stored in a cache key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheEntryPath(pub(crate) Arc<str>);

/// Logical module identifier stored in a cache key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheModuleId(pub(crate) Arc<str>);

/// Exact SHA-256 digest of a source file's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SourceSha256(pub(crate) [u8; 32]);

/// Raw file bytes read from disk under the configured size limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CacheSourceBytes(pub(crate) Vec<u8>);

/// Bounded source file bytes and host permission flags loaded on demand from disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiskSourceFile {
    /// Raw file source bytes read under the configured size cap.
    pub(crate) bytes: CacheSourceBytes,
    /// Whether the host file carries executable permission bits.
    pub(crate) executable: Flag,
    /// Whether the host file was readable (`Flag::Lowered` on `ErrorKind::PermissionDenied`).
    pub(crate) readable: Flag,
}

/// Content-addressed lookup key for one repository file including file-context metadata.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CacheKey {
    /// Repository-relative UTF-8 path.
    pub(crate) path: CacheEntryPath,
    /// Exact byte length of the source buffer.
    pub(crate) source_len: CacheByteCount,
    /// Exact SHA-256 digest of the source bytes.
    pub(crate) source_sha256: SourceSha256,
    /// Whether the file carried executable permission bits.
    pub(crate) executable: Flag,
    /// Whether the file was readable on disk.
    pub(crate) readable: Flag,
    /// Canonical module identifier when applicable.
    pub(crate) module: CacheModuleId,
}

/// Cached Stage-1 outcome for one source file preserving both hits and syntax diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CachedOutcome {
    /// File was rejected by the language parser, retaining any lexical hits and syntax diagnostics.
    Rejected {
        /// Deduplicated lexical hits emitted independently of syntax rejection.
        hits: Arc<[DirectHit]>,
        /// Parser syntax diagnostic spans collected during rejection.
        diagnostics: Arc<[ByteSpan]>,
    },
    /// File was accepted and emitted these deduplicated hits and diagnostics.
    Accepted {
        /// Deduplicated structural findings emitted for this file.
        hits: Arc<[DirectHit]>,
        /// Any non-fatal diagnostics collected during parsing.
        diagnostics: Arc<[ByteSpan]>,
    },
}

/// Lightweight probe result allowing callers to reserve memory budget before decoding large hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheProbe {
    /// Exact key hit with estimated decoded payload size in bytes.
    Hit {
        /// Estimated RAM bytes required to decode this entry's hits and diagnostics.
        estimated_decode_bytes: CacheByteCount,
    },
    /// No cached entry matched this key.
    Miss,
}

/// One decoded chunk or completion returned while streaming an entry out of the warm cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CacheReplayStep {
    /// Intermediate chunk of hits (`<= REPLAY_STREAM_CHUNK_HITS` elements).
    Chunk(Vec<DirectHit>),
    /// Final completion with acceptance, remaining tail hits, and diagnostics.
    Complete {
        /// Honest syntax acceptance stored in the cache entry.
        acceptance: SyntaxAcceptance,
        /// Remaining tail hits completing this file's replay.
        tail_hits: Vec<DirectHit>,
        /// Decoded diagnostic spans.
        diagnostics: Vec<ByteSpan>,
    },
}

/// Request opening a warm-cache session for one sealed program digest and identity domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CacheOpenRequest {
    /// Domain-separated SHA-256 fingerprint of the sealed program.
    pub(crate) fingerprint: CacheProgramDigest,
    /// Validated hit-identity domain enforced on read and write.
    pub(crate) domain: CacheDomainBounds,
}

/// Opaque handle identifying one open warm-cache batch session inside an adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchToken(pub(crate) u64);

/// Opaque handle identifying one active chunked replay reader inside a batch session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ReplayToken(pub(crate) u64);

/// Opaque handle identifying one active per-file hit-spill writer inside a batch session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SpillToken(pub(crate) u64);

/// Opened warm-cache batch metadata returned by `CacheOutboundPort::open_batch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CacheBatchOpened {
    /// Opaque token passed to subsequent probe, replay, spill, record, and flush operations.
    pub(crate) token: BatchToken,
    /// Whether the warm cache was disabled, newly created cold, or loaded from disk.
    pub(crate) status: CacheOpenStatus,
    /// Whether warm-cache lookups and writes are active for this batch.
    pub(crate) active: Flag,
}

/// Final completion metadata when committing a streamed mega-hit spill into the cache session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StreamSpillCommit {
    /// Content-addressed key of the completed file.
    pub(crate) key: CacheKey,
    /// Honest syntax acceptance verdict for the file.
    pub(crate) acceptance: SyntaxAcceptance,
    /// Collected syntax or semantic diagnostics for the file.
    pub(crate) diagnostics: Vec<ByteSpan>,
}
