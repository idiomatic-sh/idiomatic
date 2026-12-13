//! Bounded-history `CHECK_SESSION live` implementation of [`SessionReportPort`].

#[cfg(test)]
use super::connection::write_buffer;
use super::connection::{CheckSessionLineConnection, push_tally};
use super::types::TallyBuffer;
use crate::outbound::session_report::interface::SessionReportPort;
use crate::outbound::session_report::types::{
    RoundTally, SessionReportOutcome, SessionReportPoint,
};
use instrumentation::Instruments;
#[cfg(test)]
use std::io::{self, Write};
use std::sync::Arc;

/// Session report adapter recording tallies into a bounded [`TallyBuffer`] and formatting
/// `CHECK_SESSION live` lines into any [`std::io::Write`] sink.
#[derive(Debug)]
pub(crate) struct SessionReportCheckSessionLineAdapter<I> {
    /// Shared bounded tally buffer.
    buffer: Arc<TallyBuffer>,
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> SessionReportCheckSessionLineAdapter<I> {
    /// Builds an adapter bound to `connection`'s shared [`TallyBuffer`] and measuring `instruments`.
    #[must_use = "use the constructed check-session-line adapter as a SessionReportPort"]
    pub(crate) fn new(connection: CheckSessionLineConnection, instruments: I) -> Self {
        Self {
            buffer: connection.buffer,
            instruments,
        }
    }

    /// Formats the recorded session report lines into `writer`.
    #[cfg(test)]
    pub(crate) fn write<W>(&self, writer: &mut W) -> io::Result<()>
    where
        W: Write,
    {
        write_buffer(&self.buffer, writer)
    }
}

impl<I: Instruments> SessionReportPort for SessionReportCheckSessionLineAdapter<I> {
    fn round(&self, tally: &RoundTally) {
        let start = self.instruments.enter(SessionReportPoint::Round.into());
        push_tally(&self.buffer, tally);
        self.instruments.outcome(
            SessionReportPoint::Round.into(),
            SessionReportOutcome::Recorded.into(),
        );
        self.instruments.leave(start, &[]);
    }
}
