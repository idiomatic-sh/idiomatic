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

/// POSIX execute permission bitmask (`u+x | g+x | o+x`).
#[cfg(unix)]
pub(super) const POSIX_EXEC_MASK: u32 = 0o111_u32;

/// Canonical separator used in repository-relative `FilePath` values.
pub(super) const CANONICAL_SEPARATOR: char = '/';

/// Canonical separator string used when normalizing platform paths.
pub(super) const CANONICAL_SEPARATOR_STR: &str = "/";
