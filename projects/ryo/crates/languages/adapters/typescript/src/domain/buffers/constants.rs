//! Capacity limits across file boundaries.
/// Soft capacity retained in semantic, control-flow, and sibling buffers between files.
pub(crate) const SOFT_CAP_WALK_ITEMS: usize = 2_048;

/// Soft capacity retained in parsed regex pattern carrier lists between files.
pub(super) const SOFT_CAP_PATTERNS: usize = 256;

/// Soft byte capacity retained per text buffer between files (`16 KiB`).
pub(crate) const SOFT_CAP_TEXT_BYTES: usize = 16 * 1024;
