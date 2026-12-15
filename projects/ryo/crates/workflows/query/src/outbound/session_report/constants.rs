//! Stable measuring-point and outcome names for the `session_report` port.

/// Measuring point covering `SessionReportOutboundPort::round`.
pub(crate) const POINT_SESSION_REPORT_ROUND: &[u8] = b"session_report.round";

/// Outcome name when the `off` adapter drops a round tally.
pub(crate) const OUTCOME_DROPPED: &[u8] = b"dropped";

/// Outcome name when the `check_session_line` adapter records a round tally.
pub(crate) const OUTCOME_RECORDED: &[u8] = b"recorded";

/// Outcome name when the `node_counters_event` adapter emits a tracing event.
pub(crate) const OUTCOME_EMITTED: &[u8] = b"emitted";

/// Event message emitted on `ryo::node_counters`.
pub(crate) const NODE_COUNTERS_EVENT_MESSAGE: &str = "run";
