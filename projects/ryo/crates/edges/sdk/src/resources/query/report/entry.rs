//! Apply the selected round filter before forwarding each tally.

use super::interface::ReportDelivery;
use super::interface::ReportEntryServicePort;
use super::schemas::read;
use super::types::RoundPolicy;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;
use ryo_query::outbound::session_report::types::RoundTally;

/// A bound sink and its policy for zero-call rounds.
pub(super) struct ReportEntryService<R> {
    /// Reporting adapter selected at construction.
    sink: R,
    /// Determines whether empty rounds are meaningful for this sink.
    policy: RoundPolicy,
}

impl<R: SessionReportOutboundPort> ReportEntryService<R> {
    /// Bind the selected sink and filter for this session.
    pub(super) const fn new(sink: R, policy: RoundPolicy) -> Self {
        Self { sink, policy }
    }
}

impl<R: SessionReportOutboundPort> ReportEntryServicePort for ReportEntryService<R> {
    fn report(&self, tally: &RoundTally) -> ReportDelivery {
        match read(self.policy, tally.calls) {
            Ok(_calls) => {
                self.sink.round(tally);
                ReportDelivery::Forwarded
            }
            Err(_empty) => ReportDelivery::Filtered,
        }
    }
}

use super::types::{ReportPoint, SessionLineWriter};
use instrumentation::Instruments;
use std::io::{self, Write};

impl<I: Instruments> SessionLineWriter<I> {
    /// Formats the recorded `CHECK_SESSION live` summary lines into `writer`.
    ///
    /// # Errors
    ///
    /// Returns any I/O error raised by `writer`.
    pub fn write<W>(&self, writer: &mut W) -> io::Result<()>
    where
        W: Write,
    {
        self.instruments
            .measure(ReportPoint::Write.into(), || self.connection.write(writer))
    }
}
