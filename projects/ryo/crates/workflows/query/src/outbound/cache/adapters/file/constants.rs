//! Wire constants and filenames for the on-disk `cache` adapter.

/// Findings binary filename stored inside the configured cache directory.
pub(super) const FINDINGS_FILE: &str = "findings.bin";

/// Advisory lock filename protecting read-merge-write cycles in the cache directory.
pub(super) const LOCK_FILE: &str = "findings.lock";

/// Temporary file prefix used when atomically replacing `findings.bin`.
pub(super) const TEMP_FILE_PREFIX: &str = ".findings.";

/// Temporary file suffix used when atomically replacing `findings.bin`.
pub(super) const TEMP_FILE_SUFFIX: &str = ".tmp";

/// Four-byte magic prefix identifying Ryo cache files across header revisions.
pub(super) const CACHE_FILE_MAGIC: [u8; 4] = *b"RYCF";

/// Five-byte header identifying the current `findings.bin` framing layout.
pub(super) const CACHE_FILE_HEADER: [u8; 5] = *b"RYCF\x01";

/// Byte length of the leading `blake3` integrity digest.
pub(super) const CHECKSUM_BYTES: usize = 32;

/// Byte length of an encoded `u64` count or length prefix.
pub(super) const U64_BYTES: usize = 8;

/// Shared-cache readable POSIX file mode applied when persisting `findings.bin`.
#[cfg(unix)]
pub(super) const SHARED_CACHE_FILE_MODE: u32 = 0o644;

/// Diagnostic message when the configured cache directory is not a directory.
pub(super) const NOT_A_DIRECTORY_MESSAGE: &str = "cache location is not a directory";

/// Diagnostic message when an existing findings file is shorter than its header.
pub(super) const CORRUPT_TOO_SHORT_MESSAGE: &str = "corrupt cache store: file shorter than header";

/// Diagnostic message when an existing findings file fails checksum verification.
pub(super) const CORRUPT_CHECKSUM_MESSAGE: &str = "corrupt cache store: checksum mismatch";

/// Diagnostic message when an existing findings file has an invalid header.
pub(super) const CORRUPT_HEADER_MESSAGE: &str = "corrupt cache store: invalid header";

/// Diagnostic message when an existing findings file has a truncated or trailing payload.
pub(super) const CORRUPT_TRUNCATED_MESSAGE: &str = "corrupt cache store: truncated payload";

/// Diagnostic message when an existing findings file has a non-UTF-8 build identity.
pub(super) const CORRUPT_UTF8_MESSAGE: &str = "corrupt cache store: invalid UTF-8 build identity";

/// Stack buffer size used when streaming-hashing an executable without an embedded build id.
pub(super) const BUILD_HASH_BUFFER_BYTES: usize = 16_384_usize;
