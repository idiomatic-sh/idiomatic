//! Soft capacity caps retained in worker-local [`super::types::PrefixScratch`] between files.

/// Maximum number of hit entries retained in `PrefixScratch::hit_positions` (`4096 × 4 B = 16 KiB`)
/// and `PrefixScratch::multi_hits` (`4096 × 8 B = 32 KiB`) between files.
pub(crate) const SOFT_CAP_PREFIX_HITS: usize = 4_096;

/// Maximum number of active matcher entries retained in per-file scratch vectors between files.
pub(crate) const SOFT_CAP_PREFIX_ACTIVE: usize = 1_024;

/// Stable recorder identity for lazy prefix materialization.
pub(super) const TRY_MATERIALIZE: &str =
    "ryo_operators::run::concepts::prefix::service::try_materialize";
