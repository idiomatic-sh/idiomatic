//! Constants and cache bounds for the `ignore` corpus adapter.

/// Maximum number of physical entry observations retained in [`super::types::ObservedEntriesCache`].
pub(super) const OBSERVED_ENTRIES_CACHE: usize = 65_536_usize;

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

/// Maximum byte length readable into four-byte engine offsets (`u32::MAX`).
pub(super) const MAX_READ_FILE_BYTES: u64 = 4_294_967_295_u64;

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
