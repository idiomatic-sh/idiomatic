//! Bounds for the globset matching adapter.

/// Maximum number of compiled path patterns retained in the adapter cache; older entries are evicted FIFO.
pub(super) const COMPILED_PATTERNS: usize = 8_192;
