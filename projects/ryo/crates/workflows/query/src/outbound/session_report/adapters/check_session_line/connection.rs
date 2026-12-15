//! Shared handle enabling edges to format buffered `CHECK_SESSION live` lines into any writer.
use super::constants::{
    PREFIX_ADMISSION_EPOCH, PREFIX_CHECK_SESSION_LIVE, PREFIX_TM_ROUND_COUNTS, PREFIX_UNANSWERED,
    TALLY_BUFFER, ZERO_TIME,
};
use super::types::{CumulativeSessionTotals, MultiCallEpoch, TallyBuffer};
use crate::outbound::session_report::types::{RoundTally, SessionFailureReason};
use ryo_table::table::types::Count;
use std::io::{Result as IoResult, Write};
use std::sync::{Arc, PoisonError};

/// Shared handle to a bounded `TallyBuffer` passed to
/// [`crate::outbound::session_report::factory::check_session_line`].
///
/// Cloning shares the same bounded history so an edge can hand one clone to the factory and
/// format the collected report after the run completes.
#[derive(Clone, Debug, Default)]
pub struct CheckSessionLineConnection {
    /// Bounded tally history shared with the constructed adapter.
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

/// Formats cumulative totals and the latest tally in `buffer` into `writer` with zero legacy timings.
pub(super) fn write_buffer<W>(buffer: &TallyBuffer, writer: &mut W) -> IoResult<()>
where
    W: Write,
{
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

    for (reason, count) in &totals.reasons {
        let clean = sanitize_reason(reason);
        writeln!(
            writer,
            "{PREFIX_UNANSWERED}\t{}\t{clean}",
            usize::from(*count)
        )?;
    }
    writeln!(
        writer,
        "{PREFIX_ADMISSION_EPOCH} reused_binding_entries={}",
        usize::from(latest.reused_binding_entries)
    )?;
    if totals.multi_call_epoch == MultiCallEpoch::MultiCall {
        writeln!(
            writer,
            "{PREFIX_TM_ROUND_COUNTS} epochs={} bulk_screen_files={}",
            usize::from(totals.rounds),
            usize::from(latest.bulk_screen_files)
        )?;
    }
    writeln!(
        writer,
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
    )
}

impl CheckSessionLineConnection {
    /// Creates an empty bounded session-report handle.
    #[must_use = "pass a clone to session_report::factory::check_session_line and write after the run"]
    pub fn new() -> Self {
        Self::default()
    }

    /// Formats the recorded session report lines into `writer`.
    ///
    /// # Errors
    ///
    /// Returns any I/O error raised by `writer`.
    pub fn write<W>(&self, writer: &mut W) -> IoResult<()>
    where
        W: Write,
    {
        write_buffer(&self.buffer, writer)
    }

    /// Returns the number of round tallies currently retained in the bounded buffer.
    #[cfg(test)]
    pub(super) fn buffered_len(&self) -> Count {
        Count::from(
            self.buffer
                .history
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len(),
        )
    }
}
