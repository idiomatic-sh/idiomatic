//! Stable measuring point and outcome literals for the `budget` application service.

/// Measuring point recorded when checking resident memory against the run budget.
pub(super) const POINT_BUDGET_CHECK: &[u8] = b"query.budget.check";

/// Outcome recorded when resident memory fits within the budget.
pub(super) const OUTCOME_FITS: &[u8] = b"fits";

/// Outcome recorded when resident memory exceeds the budget.
pub(super) const OUTCOME_EXCEEDS: &[u8] = b"exceeds";

/// Outcome recorded when reading resident memory failed.
pub(super) const OUTCOME_READ_ERROR: &[u8] = b"read_error";

/// Sentinel active-scope count while one caller is probing the run's memory ceiling.
pub(super) const PROBING_SLOT: usize = usize::MAX;
