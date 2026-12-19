//! Shared bounded tally history and `CHECK_SESSION live` report formatter.
use super::constants::{
    PREFIX_ADMISSION_EPOCH, PREFIX_CHECK_SESSION_LIVE, PREFIX_TM_ROUND_COUNTS, PREFIX_UNANSWERED,
    TALLY_BUFFER, ZERO_TIME,
};
use super::types::{CumulativeSessionTotals, MultiCallEpoch, TallyBuffer};
use crate::outbound::session_report::types::{RoundTally, SessionFailureReason, SessionReportText};
use core::fmt::{Result as FmtResult, Write as _};
use ryo_table::table::types::Count;
use std::sync::{Arc, PoisonError};

/// Bounded `TallyBuffer` resource owned by a `check_session_line` adapter instance.
#[derive(Clone, Debug, Default)]
pub(super) struct CheckSessionLineConnection {
    /// Bounded tally history shared within one adapter instance.
    pub(super) buffer: Arc<TallyBuffer>,
}

/// Sanitizes a session failure reason for single-line tab-delimited output by replacing CR/LF/TAB.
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

/// Appends `tally` into `buffer`, updating cumulative totals and evicting the oldest snapshot when
/// at [`TALLY_BUFFER`].
pub(super) fn push_tally(buffer: &TallyBuffer, tally: &RoundTally) {
    {
        let mut totals = buffer
            .cumulative
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let round_calls = usize::from(tally.calls);
        totals.rounds = Count::from(usize::from(totals.rounds).saturating_add(1_usize));
        totals.calls = Count::from(usize::from(totals.calls).saturating_add(round_calls));
        totals.requests =
            Count::from(usize::from(totals.requests).saturating_add(usize::from(tally.requests)));
        totals.refused =
            Count::from(usize::from(totals.refused).saturating_add(usize::from(tally.refused)));
        if round_calls > 1_usize {
            totals.multi_call_epoch = MultiCallEpoch::MultiCall;
        }
        for (reason, count) in &tally.reasons {
            let prev = totals.reasons.get(reason).copied().unwrap_or_default();
            let next = Count::from(usize::from(prev).saturating_add(usize::from(*count)));
            let _old = totals.reasons.insert(reason.clone(), next);
        }
    }
    let mut guard = buffer
        .history
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if guard.len() >= TALLY_BUFFER {
        drop(guard.pop_front());
    }
    guard.push_back(tally.clone());
}

/// Formats cumulative totals and the latest tally in `buffer` into a multi-line report string with
/// zero legacy timings.
pub(super) fn format_buffer(buffer: &TallyBuffer) -> SessionReportText {
    let latest: RoundTally = {
        let guard = buffer
            .history
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.back().cloned().unwrap_or_default()
    };
    let totals: CumulativeSessionTotals = buffer
        .cumulative
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();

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
    SessionReportText::from(out)
}

impl CheckSessionLineConnection {
    /// Creates an empty bounded session-report handle.
    #[must_use = "pass into SessionReportCheckSessionLineAdapter::new"]
    pub(super) fn new() -> Self {
        Self::default()
    }
}
