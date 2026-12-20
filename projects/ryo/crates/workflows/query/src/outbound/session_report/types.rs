//! Plain data types and closed instrumentation vocabularies for the `session_report` outbound port.
use super::constants::{
    OUTCOME_DROPPED, OUTCOME_EMITTED, OUTCOME_RECORDED, POINT_SESSION_REPORT_ROUND,
};
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::{OutcomeName, PointName};
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Diagnostic failure reason aggregated inside [`RoundTally::reasons`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SessionFailureReason(pub Box<str>);

impl From<String> for SessionFailureReason {
    #[inline]
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for SessionFailureReason {
    #[inline]
    fn from(value: &str) -> Self {
        Self(Box::<str>::from(value))
    }
}

impl AsRef<str> for SessionFailureReason {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}

impl Display for SessionFailureReason {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_ref())
    }
}

/// Formatted multi-line session report text returned by [`super::interface::SessionReportOutboundPort::report`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SessionReportText(pub String);

impl From<String> for SessionReportText {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl AsRef<str> for SessionReportText {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for SessionReportText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Optional formatted session report returned by [`super::interface::SessionReportOutboundPort::report`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum FormattedSessionReport {
    /// Formatted multi-line session report text.
    Text(SessionReportText),
    /// Adapter retained no formatted report output.
    #[default]
    Silent,
}

impl From<Option<SessionReportText>> for FormattedSessionReport {
    fn from(value: Option<SessionReportText>) -> Self {
        match value {
            Some(text) => Self::Text(text),
            None => Self::Silent,
        }
    }
}

impl From<FormattedSessionReport> for Option<SessionReportText> {
    fn from(value: FormattedSessionReport) -> Self {
        match value {
            FormattedSessionReport::Text(text) => Some(text),
            FormattedSessionReport::Silent => None,
        }
    }
}

/// One completed nonempty epoch tally handed to [`super::interface::SessionReportOutboundPort::round`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RoundTally {
    /// Returned result slots.
    pub calls: Count,
    /// Input rules before admission, including refused rules.
    pub requests: Count,
    /// Current distinct schedule programs count.
    pub programs: Count,
    /// Current distinct schedule bindings count.
    pub bindings: Count,
    /// Current distinct schedule sources count.
    pub sources: Count,
    /// Current file reads count.
    pub reads: Count,
    /// Current parsed files count.
    pub files: Count,
    /// Current skipped evaluations count.
    pub skipped: Count,
    /// Current evaluated rules count.
    pub evaluated: Count,
    /// Current productive evaluations count.
    pub productive: Count,
    /// Executor file refusals count.
    pub refused_files: Count,
    /// Failed result slots count.
    pub refused: Count,
    /// Current literal screen positions count.
    pub literal_positions: Count,
    /// Current distinct pairs count.
    pub distinct_pairs: Count,
    /// Current certified pairs count.
    pub certified: Count,
    /// Certified exact witness roots proved during screen preparation.
    pub bound_proofs: Count,
    /// Current empty evaluations count.
    pub empty: Count,
    /// Current requirement programs count.
    pub requirement_programs: Count,
    /// Current requirement bindings count.
    pub requirement_bindings: Count,
    /// Current distinct visit projects count.
    pub visit_projects: Count,
    /// Current reused binding entries count.
    pub reused_binding_entries: Count,
    /// Current bulk screen files count.
    pub bulk_screen_files: Count,
    /// Step runs delta since epoch entry.
    pub step_runs: Count,
    /// Nodes made delta since epoch entry.
    pub nodes_made: Count,
    /// Failed result counts grouped by original read failure reason.
    pub reasons: BTreeMap<SessionFailureReason, Count>,
}

/// Closed vocabulary of `session_report` measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SessionReportPoint {
    /// `session_report.round`.
    Round,
}

impl From<SessionReportPoint> for PointName {
    fn from(value: SessionReportPoint) -> Self {
        match value {
            SessionReportPoint::Round => {
                const { instrumentation::point_literal(POINT_SESSION_REPORT_ROUND) }
            }
        }
    }
}

/// Closed vocabulary of `session_report` outcomes mapped to `instrumentation::OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SessionReportOutcome {
    /// Tally was discarded by the `off` adapter.
    Dropped,
    /// Tally was buffered by `check_session_line`.
    Recorded,
    /// Node counter event was emitted by `node_counters_event`.
    Emitted,
}

impl From<SessionReportOutcome> for OutcomeName {
    fn from(value: SessionReportOutcome) -> Self {
        match value {
            SessionReportOutcome::Dropped => {
                const { instrumentation::outcome_literal(OUTCOME_DROPPED) }
            }
            SessionReportOutcome::Recorded => {
                const { instrumentation::outcome_literal(OUTCOME_RECORDED) }
            }
            SessionReportOutcome::Emitted => {
                const { instrumentation::outcome_literal(OUTCOME_EMITTED) }
            }
        }
    }
}
