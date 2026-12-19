//! Stable session output measurement names and formatting constants.

/// Writing all retained rounds to the caller's stream.
pub(super) const WRITE: &[u8] = b"sdk.report.write";

/// Recording or emitting one session report round.
pub(super) const POINT_ROUND: &[u8] = b"session_report.round";

/// Outcome recorded when a round tally is stored in a session line buffer.
pub(super) const OUTCOME_RECORDED: &[u8] = b"recorded";

/// Outcome recorded when a round tally is emitted as a node counters event.
pub(super) const OUTCOME_EMITTED: &[u8] = b"emitted";

/// Maximum number of recent round tallies retained in one session line buffer.
pub(super) const TALLY_BUFFER: usize = 64_usize;

/// Prefix for unanswered failure lines.
pub(super) const PREFIX_UNANSWERED: &str = "UNANSWERED";

/// Prefix for admission-epoch reuse lines.
pub(super) const PREFIX_ADMISSION_EPOCH: &str = "ADMISSION_EPOCH";

/// Prefix for multi-call round count lines.
pub(super) const PREFIX_TM_ROUND_COUNTS: &str = "TM_ROUND_COUNTS";

/// Prefix for live check-session summary lines.
pub(super) const PREFIX_CHECK_SESSION_LIVE: &str = "CHECK_SESSION live";

/// Placeholder zero timing string matching the canonical `CHECK_SESSION live` format.
pub(super) const ZERO_TIME: &str = "0.000000";

/// Event message field emitted on target `"ryo::node_counters"`.
pub(super) const NODE_COUNTERS_EVENT_MESSAGE: &str = "run";
