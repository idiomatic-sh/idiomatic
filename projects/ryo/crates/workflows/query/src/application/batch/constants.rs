//! Instrumentation points, cache outcome labels, and digest domain tags for `BatchService`.

/// Instrumentation point recorded around single-file and streaming batch execution.
pub(super) const BATCH_SINGLE_POINT: &str = "query.batch_single";

/// Instrumentation point recorded around 2-stage multi-file batch execution.
pub(super) const BATCH_MULTI_POINT: &str = "query.batch_multi";

/// Instrumentation point recording warm-cache batch open outcome (`disabled`/`created`/`loaded`).
pub(crate) const WARM_CACHE_LOAD_POINT: &str = "query.warm_cache_load";

/// Outcome literal emitted when warm caching is disabled.
pub(super) const CACHE_OUTCOME_DISABLED: &str = "disabled";

/// Outcome literal emitted when warm caching creates a new `.ryocache` file.
pub(super) const CACHE_OUTCOME_CREATED: &str = "created";

/// Outcome literal emitted when warm caching loads an existing `.ryocache` file.
pub(super) const CACHE_OUTCOME_LOADED: &str = "loaded";

/// Domain tag partitioning cache fingerprints by pre-parse screening policy.
pub(super) const SCREEN_DOMAIN_TAG: &[u8] = b"ryo.screen.fp.v1";
