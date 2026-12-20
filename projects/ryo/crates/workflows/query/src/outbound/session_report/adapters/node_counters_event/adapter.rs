//! Tracing `ryo::node_counters` implementation of [`SessionReportOutboundPort`].

use crate::outbound::session_report::constants::NODE_COUNTERS_EVENT_MESSAGE;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use crate::outbound::session_report::types::{
    FormattedSessionReport, RoundTally, SessionReportOutcome, SessionReportPoint,
};
use instrumentation::Instruments;

/// Session report adapter emitting `tracing::info!` events on target `"ryo::node_counters"`.
#[derive(Debug)]
pub(super) struct SessionReportNodeCountersEventAdapter<I> {
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> SessionReportNodeCountersEventAdapter<I> {
    /// Builds a tracing node-counters adapter with measuring `instruments`.
    #[must_use = "use the constructed node-counters-event adapter as a SessionReportOutboundPort"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SessionReportOutboundPort for SessionReportNodeCountersEventAdapter<I> {
    fn round(&self, tally: &RoundTally) {
        let start = self.instruments.enter(SessionReportPoint::Round.into());
        let runs = u64::try_from(usize::from(tally.step_runs)).unwrap_or(u64::MAX);
        let nodes = u64::try_from(usize::from(tally.nodes_made)).unwrap_or(u64::MAX);
        tracing::info!(
            target: "ryo::node_counters",
            runs = runs,
            nodes = nodes,
            message = NODE_COUNTERS_EVENT_MESSAGE
        );
        self.instruments.outcome(
            SessionReportPoint::Round.into(),
            SessionReportOutcome::Emitted.into(),
        );
        self.instruments.leave(start, &[]);
    }

    fn report(&self) -> FormattedSessionReport {
        FormattedSessionReport::Silent
    }
}
