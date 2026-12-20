//! No-op implementation of [`SessionReportOutboundPort`].

use crate::outbound::session_report::interface::SessionReportOutboundPort;
use crate::outbound::session_report::types::{
    FormattedSessionReport, RoundTally, SessionReportOutcome, SessionReportPoint,
};
use instrumentation::Instruments;

/// Session report adapter that discards every tally without allocating or writing output.
#[derive(Debug)]
pub(super) struct SessionReportOffAdapter<I> {
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> SessionReportOffAdapter<I> {
    /// Builds a no-op session report adapter with measuring `instruments`.
    #[must_use = "use the constructed off session report adapter as a SessionReportOutboundPort"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SessionReportOutboundPort for SessionReportOffAdapter<I> {
    fn round(&self, tally: &RoundTally) {
        let _: &RoundTally = tally;
        let start = self.instruments.enter(SessionReportPoint::Round.into());
        self.instruments.outcome(
            SessionReportPoint::Round.into(),
            SessionReportOutcome::Dropped.into(),
        );
        self.instruments.leave(start, &[]);
    }

    fn report(&self) -> FormattedSessionReport {
        FormattedSessionReport::Silent
    }
}
