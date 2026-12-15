//! Stable measuring point, count, and outcome literals for the `spread` application service.

/// Upper bound on cross-file shard fan-out submitted to `SchedulerOutboundPort::spread`.
///
/// Bounding concurrent cross-file shards prevents simultaneous per-shard working-set spikes
/// across repo-wide carried populations and host tables while preserving deterministic
/// interleaved order restoration.
pub(super) const MAX_CROSS_FILE_SHARDS: usize = 2_usize;

/// Measuring point covering one cross-file shard spread.
pub(super) const POINT_SPREAD_CROSS_FILE: &[u8] = b"query.spread.cross_file";

/// Count name recording submitted cross-file shards.
pub(super) const COUNT_SHARDS_IN: &[u8] = b"shards_in";

/// Outcome recorded when all cross-file shards completed cleanly.
pub(super) const OUTCOME_COMPLETED: &[u8] = b"completed";

/// Outcome recorded when no cross-file groups were scheduled.
pub(super) const OUTCOME_EMPTY: &[u8] = b"empty";

/// Outcome recorded when worker scheduling or shard execution failed.
pub(super) const OUTCOME_FAILED: &[u8] = b"failed";
