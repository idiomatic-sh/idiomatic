//! Pure session-line history buffer configuration and formatting helpers at the `query report`
//! edge boundary.

use super::constants::{
    NODE_COUNTERS_EVENT_MESSAGE, PREFIX_ADMISSION_EPOCH, PREFIX_CHECK_SESSION_LIVE,
    PREFIX_TM_ROUND_COUNTS, PREFIX_UNANSWERED, TALLY_BUFFER, ZERO_TIME,
};
use super::types::{
    ReportSinkOutcome, ReportSinkSpec, RoundTally, SessionFailureReason, SessionReportBytes,
};
use core::fmt::{Result as FmtResult, Write as _};
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, VecDeque};

/// Whether any recorded round contained more than one call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MultiCallEpoch {
    /// Every recorded round had at most one call.
    #[default]
    SingleCall,
    /// At least one recorded round had multiple calls.
    MultiCall,
}

/// Cumulative counters retained across rounds inside [`SessionHistory`].
#[derive(Clone, Debug, Default)]
struct CumulativeSessionTotals {
    /// Number of rounds observed.
    rounds: Count,
    /// Total queries called.
    calls: Count,
    /// Total request slots processed.
    requests: Count,
    /// Total refused calls.
    refused: Count,
    /// Whether any round carried multiple calls.
    multi_call_epoch: MultiCallEpoch,
    /// Accumulated failure reasons.
    reasons: BTreeMap<SessionFailureReason, Count>,
}

/// Pure-data retained history stored under lock by `ReportEntryService`.
#[derive(Clone, Debug, Default)]
pub(super) struct SessionHistory {
    /// Cumulative totals across all rounds.
    cumulative: CumulativeSessionTotals,
    /// Bounded recent round tallies (up to configured capacity).
    history: VecDeque<RoundTally>,
}

/// Opened edge connections for `query report`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct QueryReportConnections {
    /// Maximum number of recent round tallies retained in the history ring.
    pub(crate) capacity: Count,
}

/// Opens the `query report` edge connections.
#[must_use = "pass QueryReportConnections into report composition"]
pub(crate) fn connect() -> QueryReportConnections {
    QueryReportConnections {
        capacity: Count::from(TALLY_BUFFER),
    }
}

/// Sanitizes a session failure reason for single-line tab-delimited output.
fn sanitize_reason(reason: &SessionFailureReason) -> SessionFailureReason {
    let cleaned: String = reason
        .as_ref()
        .chars()
        .map(|ch| {
            if ch == '\n' || ch == '\r' || ch == '\t' {
                ' '
            } else {
                ch
            }
        })
        .collect();
    SessionFailureReason::from(cleaned)
}

/// Appends `tally` into `state`, capping retained rounds at `capacity`.
pub(super) fn push_tally(state: &mut SessionHistory, capacity: Count, tally: &RoundTally) {
    let round_calls = usize::from(tally.calls);
    state.cumulative.rounds =
        Count::from(usize::from(state.cumulative.rounds).saturating_add(1_usize));
    state.cumulative.calls =
        Count::from(usize::from(state.cumulative.calls).saturating_add(round_calls));
    state.cumulative.requests = Count::from(
        usize::from(state.cumulative.requests).saturating_add(usize::from(tally.requests)),
    );
    state.cumulative.refused = Count::from(
        usize::from(state.cumulative.refused).saturating_add(usize::from(tally.refused)),
    );
    if round_calls > 1_usize {
        state.cumulative.multi_call_epoch = MultiCallEpoch::MultiCall;
    }
    for (reason, count) in &tally.reasons {
        let prev = state
            .cumulative
            .reasons
            .get(reason)
            .copied()
            .unwrap_or_default();
        let next = Count::from(usize::from(prev).saturating_add(usize::from(*count)));
        let _old = state.cumulative.reasons.insert(reason.clone(), next);
    }
    let cap = usize::from(capacity);
    if cap > 0_usize {
        if state.history.len() >= cap {
            drop(state.history.pop_front());
        }
        state.history.push_back(tally.clone());
    }
}

/// Applies `spec` to `state` for one forwarded round and returns its measurement outcome.
pub(super) fn record_round(
    spec: &ReportSinkSpec,
    state: &mut SessionHistory,
    tally: &RoundTally,
) -> ReportSinkOutcome {
    match spec {
        ReportSinkSpec::Off => ReportSinkOutcome::Recorded,
        ReportSinkSpec::SessionLine { capacity } => {
            push_tally(state, *capacity, tally);
            ReportSinkOutcome::Recorded
        }
        ReportSinkSpec::NodeCounters => {
            let runs = u64::try_from(usize::from(tally.step_runs)).unwrap_or(u64::MAX);
            let nodes = u64::try_from(usize::from(tally.nodes_made)).unwrap_or(u64::MAX);
            tracing::info!(
                target: "ryo::node_counters",
                runs = runs,
                nodes = nodes,
                message = NODE_COUNTERS_EVENT_MESSAGE,
            );
            ReportSinkOutcome::Emitted
        }
    }
}

/// Formats the recorded `CHECK_SESSION live` summary lines into an owned byte buffer.
#[must_use = "write the rendered session lines"]
pub(super) fn format_session_lines(state: &SessionHistory) -> SessionReportBytes {
    let latest: RoundTally = state.history.back().cloned().unwrap_or_default();
    let totals = &state.cumulative;

    let mut out = String::new();
    for (reason, count) in &totals.reasons {
        let clean = sanitize_reason(reason);
        let _written: FmtResult =
            writeln!(out, "{PREFIX_UNANSWERED}\t{}\t{clean}", usize::from(*count));
    }
    let _written_epoch: FmtResult = writeln!(
        out,
        "{PREFIX_ADMISSION_EPOCH} reused_binding_entries={}",
        usize::from(latest.reused_binding_entries)
    );
    if totals.multi_call_epoch == MultiCallEpoch::MultiCall {
        let _written_rounds: FmtResult = writeln!(
            out,
            "{PREFIX_TM_ROUND_COUNTS} epochs={} bulk_screen_files={}",
            usize::from(totals.rounds),
            usize::from(latest.bulk_screen_files)
        );
    }
    let _written_live: FmtResult = writeln!(
        out,
        "{PREFIX_CHECK_SESSION_LIVE} calls={} requests={} \
         failed_calls={} programs={} bindings={} sources={} reads={} parses={} \
         distinct_pairs={} skipped={} evaluated={} productive={} empty={} refused={} \
         prep={ZERO_TIME} read_parse={ZERO_TIME} first={ZERO_TIME} second={ZERO_TIME} \
         project={ZERO_TIME} assembly={ZERO_TIME} admission={ZERO_TIME} \
         bound_proofs={} literal_positions={} certified_pairs={} \
         requirement_programs={} requirement_bindings={} visit_projects={}",
        usize::from(totals.calls),
        usize::from(totals.requests),
        usize::from(totals.refused),
        usize::from(latest.programs),
        usize::from(latest.bindings),
        usize::from(latest.sources),
        usize::from(latest.reads),
        usize::from(latest.files),
        usize::from(latest.distinct_pairs),
        usize::from(latest.skipped),
        usize::from(latest.evaluated),
        usize::from(latest.productive),
        usize::from(latest.empty),
        usize::from(latest.refused_files),
        usize::from(latest.bound_proofs),
        usize::from(latest.literal_positions),
        usize::from(latest.certified),
        usize::from(latest.requirement_programs),
        usize::from(latest.requirement_bindings),
        usize::from(latest.visit_projects),
    );
    SessionReportBytes(out.into_bytes())
}

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;
