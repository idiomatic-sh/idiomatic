//! On-disk filenames, size limits, and retention constants for `.ryopack` caching.

/// Subdirectory inside the configured cache root storing precompiled `.ryopack` files.
pub(super) const PACKS_SUBDIR: &str = "packs";

/// File extension identifying precompiled rule packs inside `packs/`.
pub(super) const PACK_FILE_EXTENSION: &str = ".ryopack";

/// Temporary filename prefix used when atomically persisting a `.ryopack` file.
pub(super) const PACK_TEMP_PREFIX: &str = ".ryopack.";

/// Temporary filename suffix used when atomically persisting a `.ryopack` file.
pub(super) const PACK_TEMP_SUFFIX: &str = ".tmp";

/// Maximum number of `.ryopack` files retained inside `<cache_dir>/packs/` after eviction.
pub(super) const MAX_CACHED_PACKS: usize = 8;

/// Maximum `.ryopack` file size read from disk (`256 MiB`) so corrupted files cannot OOM.
pub(super) const MAX_PACK_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// Shared-readable POSIX file mode applied when persisting `.ryopack` files on Unix.
#[cfg(unix)]
pub(super) const SHARED_PACK_FILE_MODE: u32 = 0o644;

/// Stack buffer size used when streaming-hashing an executable without an embedded build id.
pub(super) const BUILD_HASH_BUFFER_BYTES: usize = 16_384_usize;
