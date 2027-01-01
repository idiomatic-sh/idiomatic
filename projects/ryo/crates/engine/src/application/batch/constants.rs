//! Instrumentation points, cache outcome labels, and digest domain tags for `BatchService`.

/// Instrumentation point recorded around single-file and streaming batch execution.
pub(super) const BATCH_SINGLE_POINT: &str = "query.batch_single";

/// Instrumentation point recorded around 2-stage multi-file batch execution.
pub(super) const BATCH_MULTI_POINT: &str = "query.batch_multi";

/// Instrumentation point recording warm-cache batch open outcome (`disabled`/`created`/`loaded`).
pub(crate) const WARM_CACHE_LOAD_POINT: &str = "query.warm_cache_load";

/// Domain tag partitioning cache fingerprints by pre-parse screening policy.
pub(super) const SCREEN_DOMAIN_TAG: &[u8] = b"ryo.screen.fp.v1";

/// Maximum file count scheduled per pull-stream execution window.
pub(super) const PULL_STREAM_WINDOW_FILES: usize = 32_usize;

/// Soft estimated source-byte cap per pull-stream execution window (always at least one file).
pub(super) const PULL_STREAM_WINDOW_BYTES: u64 = 16_u64 * 1024_u64 * 1024_u64;
