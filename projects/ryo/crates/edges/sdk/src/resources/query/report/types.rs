//! SDK report handles, tally vocabulary, sink specifications, and instrumentation vocabulary.

use super::constants::{OUTCOME_EMITTED, OUTCOME_RECORDED, POINT_ROUND, WRITE};
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::{OutcomeName, PointName};
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Sanitized diagnostic text for an unanswered round failure reason.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionFailureReason(pub String);

impl From<String> for SessionFailureReason {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for SessionFailureReason {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for SessionFailureReason {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for SessionFailureReason {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Counters captured for one completed query round.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoundTally {
    /// Number of queries submitted in this round.
    pub calls: Count,
    /// Number of request slots processed in this round.
    pub requests: Count,
    /// Number of refused calls in this round.
    pub refused: Count,
    /// Distinct programs prepared.
    pub programs: Count,
    /// Active rule bindings prepared.
    pub bindings: Count,
    /// Candidate source files considered.
    pub sources: Count,
    /// Files read from disk or memory.
    pub reads: Count,
    /// Files parsed in this round.
    pub files: Count,
    /// Distinct `(file, rule)` pairs evaluated.
    pub distinct_pairs: Count,
    /// Skipped rule evaluations.
    pub skipped: Count,
    /// Rules evaluated.
    pub evaluated: Count,
    /// Productive rule evaluations emitting at least one row.
    pub productive: Count,
    /// Rule evaluations emitting zero rows.
    pub empty: Count,
    /// Files refused during evaluation.
    pub refused_files: Count,
    /// Admission binding entries reused across rounds.
    pub reused_binding_entries: Count,
    /// Files screened via bulk screening.
    pub bulk_screen_files: Count,
    /// Bound screen proofs evaluated.
    pub bound_proofs: Count,
    /// Literal positions inspected.
    pub literal_positions: Count,
    /// Certified `(file, rule)` pairs.
    pub certified: Count,
    /// Requirement programs compiled.
    pub requirement_programs: Count,
    /// Requirement bindings compiled.
    pub requirement_bindings: Count,
    /// Cross-file project visits executed.
    pub visit_projects: Count,
    /// Unanswered failure counts keyed by diagnostic reason.
    pub reasons: BTreeMap<SessionFailureReason, Count>,
}

/// Whether a reporting adapter should receive empty tallies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoundPolicy {
    /// Deliver every submitted tally, including empty rounds.
    All,
    /// A zero-call round does not contribute to the session history.
    NonEmpty,
}

/// Whether a composed `Linter` observes session reports from `ryo_query`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReportMode {
    /// Silent reporting (`Linter::new`): no session report buffer is retained inside `ryo_query`.
    Silent,
    /// Active reporting (`Linter::instrumented`): observe each completed round and forward its tally.
    Observed,
}

/// Rendered UTF-8 byte buffer of `CHECK_SESSION live` report lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionReportBytes(pub Vec<u8>);

/// Built-in reporting mode configured inside `ReportEntryService`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReportSinkSpec {
    /// Discard every round silently.
    Off,
    /// Retain a bounded `CHECK_SESSION live` round history of up to `capacity` rounds.
    SessionLine {
        /// Maximum number of retained rounds.
        capacity: Count,
    },
    /// Emit one node-counters event per forwarded round.
    NodeCounters,
}

/// SDK adapter supplying one session sink to [`crate::query::Linter`].
///
/// [`ReportAdapter::check_session_line`] and [`ReportAdapter::check_session_line_with`] return
/// cloneable adapters that share a bounded history and its formatting writer.
#[derive(Clone, Debug)]
pub struct ReportAdapter<R, W = ()> {
    /// Entry bound to the selected output.
    pub(crate) entry: R,
    /// Session history writer when the sink supports formatting.
    pub(crate) writer: W,
}

impl<R, W> ReportAdapter<R, W> {
    /// Retain the formatting writer after submitting the session's rounds.
    #[must_use = "write the session history with this handle"]
    pub fn into_writer(self) -> W {
        self.writer
    }
}

/// A write-only handle to the bounded session history shared with its report entry.
#[derive(Clone, Debug)]
pub struct SessionLineWriter<R> {
    /// Shared report entry holding the bounded session history.
    pub(crate) entry: R,
}

/// SDK operations on the retained session history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReportPoint {
    /// Write the caller-visible report.
    Write,
    /// Record or emit one session round tally.
    Round,
}

impl From<ReportPoint> for PointName {
    fn from(point: ReportPoint) -> Self {
        match point {
            ReportPoint::Write => const { instrumentation::point_literal(WRITE) },
            ReportPoint::Round => const { instrumentation::point_literal(POINT_ROUND) },
        }
    }
}

/// Closed outcome vocabulary for session report round sinks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReportSinkOutcome {
    /// Round tally recorded into the session line buffer.
    Recorded,
    /// Round tally emitted as a node counters event.
    Emitted,
}

impl From<ReportSinkOutcome> for OutcomeName {
    fn from(outcome: ReportSinkOutcome) -> Self {
        match outcome {
            ReportSinkOutcome::Recorded => {
                const { instrumentation::outcome_literal(OUTCOME_RECORDED) }
            }
            ReportSinkOutcome::Emitted => {
                const { instrumentation::outcome_literal(OUTCOME_EMITTED) }
            }
        }
    }
}
