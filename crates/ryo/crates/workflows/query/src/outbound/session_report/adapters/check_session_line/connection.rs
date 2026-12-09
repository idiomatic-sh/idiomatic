//! Shared handle enabling edges to format buffered `CHECK_SESSION live` lines into any writer.

use super::constants::{
    PREFIX_ADMISSION_EPOCH, PREFIX_CHECK_SESSION_LIVE, PREFIX_TM_ROUND_COUNTS, PREFIX_UNANSWERED,
    TALLY_BUFFER, ZERO_TIME,
};
use super::types::TallyBuffer;
use crate::outbound::session_report::types::{RoundTally, SessionFailureReason};
#[cfg(test)]
use ryo_table::Count;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::{Arc, PoisonError};

/// Shared handle to a bounded [`TallyBuffer`] passed to
/// [`crate::outbound::session_report::factory::check_session_line`].
///
/// Cloning shares the same bounded history so an edge can hand one clone to the factory and
/// format the collected report after the run completes.
#[derive(Clone, Debug, Default)]
pub struct CheckSessionLineConnection {
    /// Bounded tally history shared with the constructed adapter.
    pub(super) buffer: Arc<TallyBuffer>,
}

/// Appends `tally` into `buffer`, evicting the oldest snapshot when at [`TALLY_BUFFER`].
pub(super) fn push_tally(buffer: &TallyBuffer, tally: &RoundTally) {
    let mut guard = buffer
        .history
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if guard.len() >= TALLY_BUFFER {
        drop(guard.pop_front());
    }
    guard.push_back(tally.clone());
}

/// Formats all buffered tallies in `buffer` into `writer` with zero legacy timings.
pub(super) fn write_buffer<W>(buffer: &TallyBuffer, writer: &mut W) -> io::Result<()>
where
    W: Write,
{
    let snapshot: Vec<RoundTally> = {
        let guard = buffer
            .history
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.iter().cloned().collect()
    };

    let mut total_calls = 0_usize;
    let mut total_requests = 0_usize;
    let mut total_refused = 0_usize;
    let mut multi_call_epoch = false;
    let mut reasons: BTreeMap<SessionFailureReason, usize> = BTreeMap::new();

    for entry in &snapshot {
        let round_calls = usize::from(entry.calls);
        total_calls = total_calls.saturating_add(round_calls);
        total_requests = total_requests.saturating_add(usize::from(entry.requests));
        total_refused = total_refused.saturating_add(usize::from(entry.refused));
        if round_calls > 1_usize {
            multi_call_epoch = true;
        }
        for (reason, count) in &entry.reasons {
            let slot = reasons.entry(reason.clone()).or_insert(0_usize);
            *slot = slot.saturating_add(usize::from(*count));
        }
    }

    let latest = snapshot.last().cloned().unwrap_or_default();

    for (reason, count) in &reasons {
        writeln!(writer, "{PREFIX_UNANSWERED}\t{count}\t{reason}")?;
    }
    writeln!(
        writer,
        "{PREFIX_ADMISSION_EPOCH} reused_binding_entries={}",
        usize::from(latest.reused_binding_entries)
    )?;
    if multi_call_epoch {
        writeln!(
            writer,
            "{PREFIX_TM_ROUND_COUNTS} epochs={} bulk_screen_files={}",
            snapshot.len(),
            usize::from(latest.bulk_screen_files)
        )?;
    }
    writeln!(
        writer,
        "{PREFIX_CHECK_SESSION_LIVE} calls={total_calls} requests={total_requests} \
         failed_calls={total_refused} programs={} bindings={} sources={} reads={} parses={} \
         distinct_pairs={} skipped={} evaluated={} productive={} empty={} refused={} \
         prep={ZERO_TIME} read_parse={ZERO_TIME} first={ZERO_TIME} second={ZERO_TIME} \
         project={ZERO_TIME} assembly={ZERO_TIME} admission={ZERO_TIME} \
         bound_proofs={ZERO_TIME} literal_positions={} certified_pairs={} \
         requirement_programs={} requirement_bindings={} visit_projects={}",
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
    pub fn write<W>(&self, writer: &mut W) -> io::Result<()>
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
