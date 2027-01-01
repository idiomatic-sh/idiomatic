//! LPT scheduling thresholds, worker stack sizing, and debug labels.

/// Minimum estimated file byte length routed to 1-file LPT chunks instead of multi-file chunks.
pub(crate) const LARGE_FILE_BYTES: u64 = 16_384_u64;

/// Number of small files claimed per atomic work-stealing step below `LARGE_FILE_BYTES`.
pub(crate) const SMALL_CHUNK_FILES: usize = 32_usize;

/// Soft ceiling on concurrent in-flight source bytes across parallel workers (`256 MiB`).
pub(crate) const MAX_INFLIGHT_BYTES: u64 = 256_u64 * 1024_u64 * 1024_u64;

/// Dedicated OS stack size for scoped worker threads (`8 MiB`) to survive deeply nested ASTs.
pub(crate) const WORKER_STACK_BYTES: usize = 8_usize * 1024_usize * 1024_usize;

/// Debug struct label for opaque callback wrappers on `SchedulerScopedThreadsAdapter`.
pub(crate) const CALLBACK_DEBUG_LABEL: &str = "Callback";
