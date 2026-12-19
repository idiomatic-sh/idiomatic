//! Lint dispatch measurements.

/// Point name emitted around `Linter` construction.
pub(super) const POINT_LINTER_NEW: &[u8] = b"sdk.linter.new";

/// Point name emitted around non-empty `Linter::lint` rounds.
pub(super) const POINT_LINTER_LINT: &[u8] = b"sdk.linter.lint";

/// Count name for input request counts leaving `Linter::lint`.
pub(super) const COUNT_ROWS_IN: &[u8] = b"rows_in";

/// Count name for output answer counts leaving `Linter::lint`.
pub(super) const COUNT_ROWS_OUT: &[u8] = b"rows_out";
