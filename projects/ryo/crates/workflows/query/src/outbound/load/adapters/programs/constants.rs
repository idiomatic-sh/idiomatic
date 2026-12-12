//! Wire format constants, filenames, and retention limits for on-disk `.ryopack` caching.

/// Subdirectory inside the configured cache root storing precompiled `.ryopack` files.
pub(super) const PACKS_SUBDIR: &str = "packs";

/// File extension identifying precompiled rule packs inside `packs/`.
pub(super) const PACK_FILE_EXTENSION: &str = ".ryopack";

/// Temporary filename prefix used when atomically persisting a `.ryopack` file.
pub(super) const PACK_TEMP_PREFIX: &str = ".ryopack.";

/// Temporary filename suffix used when atomically persisting a `.ryopack` file.
pub(super) const PACK_TEMP_SUFFIX: &str = ".tmp";

/// Five-byte header identifying the current `.ryopack` framing version (`RYPK\x01`).
pub(super) const PACK_FILE_HEADER: [u8; 5] = *b"RYPK\x01";

/// Byte length of the leading `blake3` checksum covering the framed body.
pub(super) const PACK_CHECKSUM_BYTES: usize = 32;

/// Byte length of the canonical `blake3` group key embedded inside each `.ryopack` header.
pub(super) const GROUP_KEY_BYTES: usize = 32;

/// Byte length of a little-endian `u64` length prefix.
pub(super) const PACK_U64_BYTES: usize = 8;

/// Maximum number of `.ryopack` files retained inside `<cache_dir>/packs/` after eviction.
pub(super) const MAX_CACHED_PACKS: usize = 8;

/// Maximum `.ryopack` file size read from disk (`256 MiB`) so corrupted files cannot OOM.
pub(super) const MAX_PACK_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// Shared-readable POSIX file mode applied when persisting `.ryopack` files on Unix.
#[cfg(unix)]
pub(super) const SHARED_PACK_FILE_MODE: u32 = 0o644;
