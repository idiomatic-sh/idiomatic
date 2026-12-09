//! Wire constants and filenames for the on-disk `cache` adapter.

/// Subdirectory created inside `CacheDirectory` to hold cache artifacts.
pub(super) const CACHE_SUBDIR: &str = ".ryo_cache";

/// Findings binary filename stored inside [`CACHE_SUBDIR`].
pub(super) const FINDINGS_FILE: &str = "findings.bin";

/// 8-byte magic header identifying the findings cache format.
pub(super) const FILE_MAGIC: &[u8; 8] = b"RYOCACHE";

/// Binary wire format version number.
pub(super) const FILE_VERSION: u32 = 1;

/// Byte length of the leading `blake3` integrity digest.
pub(super) const CHECKSUM_BYTES: usize = 32;

/// Byte length of an encoded `u64` count or length prefix.
pub(super) const U64_BYTES: usize = 8;

/// Byte length of the encoded `u32` version prefix.
pub(super) const U32_BYTES: usize = 4;

/// Diagnostic message when the configured cache root is not a directory.
pub(super) const NOT_A_DIRECTORY_MESSAGE: &str = "cache location is not a directory";

/// Diagnostic message when `.ryo_cache` inside the cache root is not a directory.
pub(super) const CACHE_DIR_NOT_DIRECTORY_MESSAGE: &str = "cache subdirectory is not a directory";
