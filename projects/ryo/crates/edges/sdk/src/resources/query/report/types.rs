//! SDK report handles, tally vocabulary, sink specifications, and instrumentation vocabulary.

use super::constants::{OUTCOME_EMITTED, OUTCOME_RECORDED, POINT_ROUND, WRITE};
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::{OutcomeName, PointName};
use ryo_query::inbound::use_cases::query::types::{
    QueryNumber, QueryRoundTally, SessionReportSelection,
};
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
    /// Total evaluation step runs executed.
    pub step_runs: Count,
    /// Total syntax/table nodes constructed.
    pub nodes_made: Count,
    /// Unanswered failure counts keyed by diagnostic reason.
    pub reasons: BTreeMap<SessionFailureReason, Count>,
}

/// Converts a non-negative workflow counter into a [`Count`].
fn count_from_query(value: QueryNumber) -> Count {
    match usize::try_from(value.0) {
        Ok(count) => Count::from(count),
        Err(_) if value.0 < 0 => Count::from(0_usize),
        Err(_) => Count::from(usize::MAX),
    }
}

impl From<&QueryRoundTally> for RoundTally {
    fn from(tally: &QueryRoundTally) -> Self {
        let mut reasons = BTreeMap::new();
        for (reason, count) in &tally.reasons {
            let _prev = reasons.insert(
                SessionFailureReason::from(reason.as_ref()),
                count_from_query(*count),
            );
        }
        Self {
            calls: count_from_query(tally.calls),
            requests: count_from_query(tally.requests),
            refused: count_from_query(tally.failed_calls),
            programs: count_from_query(tally.programs),
            bindings: count_from_query(tally.bindings),
            sources: count_from_query(tally.sources),
            reads: count_from_query(tally.reads),
            files: count_from_query(tally.parses),
            distinct_pairs: count_from_query(tally.distinct_pairs),
            skipped: count_from_query(tally.skipped),
            evaluated: count_from_query(tally.evaluated),
            productive: count_from_query(tally.productive),
            empty: count_from_query(tally.empty),
            refused_files: count_from_query(tally.refused_files),
            reused_binding_entries: count_from_query(tally.reused_binding_entries),
            bulk_screen_files: count_from_query(tally.bulk_screen_files),
            bound_proofs: count_from_query(tally.bound_proofs),
            literal_positions: count_from_query(tally.literal_positions),
            certified: count_from_query(tally.certified),
            requirement_programs: count_from_query(tally.requirement_programs),
            requirement_bindings: count_from_query(tally.requirement_bindings),
            visit_projects: count_from_query(tally.visit_projects),
            step_runs: count_from_query(tally.step_runs),
            nodes_made: count_from_query(tally.nodes_made),
            reasons,
        }
    }
}

/// Whether completed round tallies should be forwarded to `ReportEntryServicePort::report`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TallyDelivery {
    /// Workflow handles or discards reporting directly; skip SDK tally forwarding.
    Bypass,
    /// Forward typed per-round tallies into the SDK report sink.
    Deliver,
}

impl ReportSinkSpec {
    /// Translates this sink into the workflow [`SessionReportSelection`].
    pub(super) const fn workflow_selection(&self) -> SessionReportSelection {
        match self {
            Self::Off | Self::SessionLine { .. } => SessionReportSelection::Off,
            Self::NodeCounters => SessionReportSelection::NodeCountersEvent,
        }
    }

    /// Returns whether `SdkQueryUseCaseImpl` should forward typed round tallies to this sink.
    pub(super) const fn tally_delivery(&self) -> TallyDelivery {
        match self {
            Self::SessionLine { .. } => TallyDelivery::Deliver,
            Self::Off | Self::NodeCounters => TallyDelivery::Bypass,
        }
    }
}

/// Whether a reporting adapter should receive empty tallies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoundPolicy {
    /// Deliver every submitted tally, including empty rounds.
    All,
    /// A zero-call round does not contribute to the session history.
    NonEmpty,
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
