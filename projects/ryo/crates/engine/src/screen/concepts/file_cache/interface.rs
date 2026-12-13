//! Lifetime of cached entries for one file.

/// Lifetime of cached entries for one file.
pub(crate) trait FileCache {
    /// Discard entries at a file boundary, retaining scratch capacity.
    fn clear(&mut self);
    /// Discard entries and shrink oversized buffers.
    fn clear_and_shrink(&mut self);
}
