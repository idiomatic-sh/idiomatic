//! Instrumentation point and outcome constants for batch query execution.

/// Point name recorded for each batch query run.
pub(crate) const QUERY_RUN_POINT: &[u8] = b"query.run";
/// Point name recorded when loading or creating a warm cache file.
pub(crate) const WARM_CACHE_LOAD_POINT: &[u8] = b"warm_cache.load";
/// Outcome name emitted when an existing warm cache file is loaded from disk.
pub(crate) const WARM_CACHE_LOADED_OUTCOME: &[u8] = b"loaded";
/// Outcome name emitted when a new warm cache file is initialized on cold run.
pub(crate) const WARM_CACHE_CREATED_OUTCOME: &[u8] = b"created";
/// Point name recorded around each single-session match-and-extract step.
pub(crate) const ENGINE_EXECUTE_AND_EXTRACT_POINT: &[u8] = b"engine.execute_and_extract";

/// Losslessly widen a platform `usize` to `u64` without `as` casts or lossy fallbacks.
#[inline]
pub(super) const fn usize_to_u64(val: usize) -> u64 {
    #[cfg(target_pointer_width = "64")]
    {
        u64::from_le_bytes(val.to_le_bytes())
    }
    #[cfg(target_pointer_width = "32")]
    {
        u64::from(u32::from_le_bytes(val.to_le_bytes()))
    }
    #[cfg(target_pointer_width = "16")]
    {
        u64::from(u16::from_le_bytes(val.to_le_bytes()))
    }
}
