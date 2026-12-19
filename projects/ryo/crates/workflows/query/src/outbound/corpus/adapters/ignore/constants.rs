//! Constants for the `ignore` corpus adapter.

/// Git metadata directory excluded from walked inventories.
pub(super) const GIT_DIRECTORY: &str = ".git";

/// Prefix indicating a root-relative skipped directory entry.
pub(super) const EXACT_SKIP_PREFIX: &str = "./";

/// Nanoseconds per second for Unix `ctime` timestamp conversion.
#[cfg(unix)]
pub(super) const NANOS_PER_SECOND: u64 = 1_000_000_000_u64;

/// POSIX execute permission bitmask matching Git (`u+x`, `0o100`).
#[cfg(unix)]
pub(super) const POSIX_EXEC_MASK: u32 = 0o100_u32;

/// Diagnostic message when a listed or read target is not a regular file (e.g. FIFO, socket, dir).
pub(super) const NOT_REGULAR_FILE_MESSAGE: &str = "entry is not a regular file";

/// Diagnostic message when a caller-supplied path attempts to escape the repository root.
pub(super) const PATH_ESCAPES_ROOT_MESSAGE: &str = "path must be relative and stay within root";

/// Diagnostic message when a walked filename is not valid UTF-8.
pub(super) const NON_UTF8_PATH_MESSAGE: &str = "path is not valid UTF-8";

/// Canonical separator used in repository-relative `FilePath` values.
pub(super) const CANONICAL_SEPARATOR: char = '/';

/// Canonical separator string used when normalizing platform paths.
pub(super) const CANONICAL_SEPARATOR_STR: &str = "/";

/// 128-bit FNV-1a offset basis matching language project dependency fingerprints.
pub(super) const FNV1A_OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;

/// 128-bit FNV-1a prime matching language project dependency fingerprints.
pub(super) const FNV1A_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

/// Stack buffer size used when streaming-hashing a consulted ancestor configuration file.
pub(super) const ANCESTOR_HASH_BUFFER_BYTES: usize = 16_384_usize;

/// Parent-directory path segment leading an ancestor dependency path.
pub(super) const PARENT_SEGMENT: &str = "..";

/// Current-directory path segment rejected inside canonical ancestor dependency paths.
pub(super) const CURRENT_SEGMENT: &str = ".";

/// Backslash character rejected inside canonical ancestor dependency paths.
pub(super) const BACKSLASH_CHAR: char = '\\';

/// Drive/volume colon character rejected inside canonical ancestor dependency paths.
pub(super) const COLON_CHAR: char = ':';

/// NUL character rejected inside canonical ancestor dependency paths.
pub(super) const NUL_CHAR: char = '\0';
