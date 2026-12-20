//! Bounded-history `CHECK_SESSION live` implementation of [`SessionReportOutboundPort`].
use super::connection;
use super::connection::CheckSessionLineConnection;
use super::types::TallyBuffer;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use crate::outbound::session_report::types::{
    FormattedSessionReport, RoundTally, SessionReportOutcome, SessionReportPoint,
};
use instrumentation::Instruments;
use std::sync::Arc;

/// Session report adapter recording tallies into a bounded [`TallyBuffer`] and formatting
/// `CHECK_SESSION live` lines into any [`std::io::Write`] sink.
#[derive(Debug)]
pub(super) struct SessionReportCheckSessionLineAdapter<I> {
    /// Shared bounded tally buffer.
    buffer: Arc<TallyBuffer>,
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> SessionReportCheckSessionLineAdapter<I> {
    /// Builds an adapter bound to `connection`'s shared [`TallyBuffer`] and measuring `instruments`.
    #[must_use = "use the constructed check-session-line adapter as a SessionReportOutboundPort"]
    pub(super) fn new(connection: CheckSessionLineConnection, instruments: I) -> Self {
        Self {
            buffer: connection.buffer,
            instruments,
        }
    }
}

impl<I: Instruments> SessionReportOutboundPort for SessionReportCheckSessionLineAdapter<I> {
    fn round(&self, tally: &RoundTally) {
        let start = self.instruments.enter(SessionReportPoint::Round.into());
        connection::push_tally(&self.buffer, tally);
        self.instruments.outcome(
            SessionReportPoint::Round.into(),
            SessionReportOutcome::Recorded.into(),
        );
        self.instruments.leave(start, &[]);
    }

    fn report(&self) -> FormattedSessionReport {
        FormattedSessionReport::Text(connection::format_buffer(&self.buffer))
    }
}
