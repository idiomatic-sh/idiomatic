//! Wire constants and buffer sizes for the packed disk warm-cache adapter.

/// 8-byte header prefix identifying packed `.ryocache` files.
pub(super) const HEADER_PREFIX: &[u8; 8] = b"RYOC0004";
/// Outcome tag encoding a syntax-rejected file with optional lexical hits and syntax diagnostics.
pub(super) const TAG_REJECTED: u8 = 0;
/// Outcome tag encoding an accepted file with zero or more hits and optional diagnostics.
pub(super) const TAG_ACCEPTED: u8 = 1;
/// Byte width of one serialized `DirectHit`.
pub(super) const HIT_BYTES: usize = 22;
/// Byte width of one serialized diagnostic `ByteSpan`.
pub(super) const DIAG_BYTES: usize = 8;
/// Byte width of the trailing SHA-256 payload integrity checksum.
pub(super) const CHECKSUM_BYTES: usize = 32;
/// Fixed per-entry wire overhead excluding `path`, `module`, hits, and diagnostics.
pub(super) const FIXED_ENTRY_HEADER_BYTES: usize = 59;
/// Streaming buffered reader/writer capacity (64 KiB).
pub(super) const STREAM_BUFFER_BYTES: usize = 64 * 1024;
/// Number of fixed-width `DirectHit` records transferred per stack-buffered chunk.
pub(super) const HIT_CHUNK_COUNT: usize = 512;
/// Number of fixed-width diagnostic `ByteSpan` records transferred per stack-buffered chunk.
pub(super) const DIAG_CHUNK_COUNT: usize = 512;
/// Stack transfer buffer size (16 KiB) for raw entry and spill copying.
pub(super) const RAW_COPY_CHUNK_BYTES: usize = 16 * 1024;
/// Pending hit count threshold above which newly recorded cache updates spill to disk.
pub(super) const PENDING_SPILL_THRESHOLD: usize = 2_000_000;
/// Cache file extension appended to the 64-character hex program digest.
pub(super) const CACHE_FILE_EXTENSION: &str = ".ryocache";
/// Fallback file stem when a cache path has no file name.
pub(super) const FALLBACK_FILE_STEM: &str = "cache";
/// Suffix appended to the lockfile guarding atomic cache publication.
pub(super) const LOCK_FILE_SUFFIX: &str = "-ryolock";
/// Leading dot prefix for hidden temporary and lock files inside the cache directory.
pub(super) const HIDDEN_FILE_PREFIX: &str = ".";
/// Maximum concurrent active batch, replay, or spill sessions retained by `ActiveCacheSessions`.
pub(super) const ACTIVE_CACHE_SESSIONS: usize = 4_096;
/// Maximum symbolic link hops permitted while validating containment inside `root`.
pub(super) const MAX_SYMLINK_HOPS: usize = 16;
/// Byte sequence for a bare current-directory path (`.`).
pub(super) const PATH_DOT_BYTES: &[u8] = b".";
/// Byte sequence for a POSIX trailing directory separator (`/`).
pub(super) const PATH_SLASH_BYTES: &[u8] = b"/";
/// Byte sequence for a POSIX trailing directory dot (`/.`).
pub(super) const PATH_SLASH_DOT_BYTES: &[u8] = b"/.";
/// Byte sequence for a Windows trailing directory separator (`\`).
pub(super) const PATH_BACKSLASH_BYTES: &[u8] = b"\\";
/// Byte sequence for a Windows trailing directory dot (`\.`).
pub(super) const PATH_BACKSLASH_DOT_BYTES: &[u8] = b"\\.";
/// Closed instrumentation point literal recorded when opening a disk warm-cache batch.
pub(super) const CACHE_DISK_POINT: &str = "query.cache_disk";
