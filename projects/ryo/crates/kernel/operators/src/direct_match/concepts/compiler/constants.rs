//! Profile reporting limits owned by the pack compiler orchestrator.

/// Maximum number of high-fanout kinds reported in `ProgramProfile`.
pub(super) const HIGH_FANOUT_LIMIT: usize = 12;
/// Maximum number of shared-prefix fusion groups reported in `ProgramProfile`.
pub(super) const SHARED_PREFIX_LIMIT: usize = 16;
