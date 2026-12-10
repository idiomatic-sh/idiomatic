//! Bounds and line labels for the `check_session_line` session report adapter.

/// Maximum number of recent [`crate::outbound::session_report::types::RoundTally`] snapshots
/// retained inside [`super::types::TallyBuffer`].
pub(super) const TALLY_BUFFER: usize = 64_usize;

/// Line prefix for refused-call reason summaries.
pub(super) const PREFIX_UNANSWERED: &str = "UNANSWERED";

/// Line prefix for admission epoch binding reuse totals.
pub(super) const PREFIX_ADMISSION_EPOCH: &str = "ADMISSION_EPOCH";

/// Line prefix for multi-call round counts.
pub(super) const PREFIX_TM_ROUND_COUNTS: &str = "TM_ROUND_COUNTS";

/// Line prefix for the `CHECK_SESSION live` summary line.
pub(super) const PREFIX_CHECK_SESSION_LIVE: &str = "CHECK_SESSION live";

/// Zero legacy phase timing literal (timings are collected exclusively by `Instruments`).
pub(super) const ZERO_TIME: &str = "0.000000";
