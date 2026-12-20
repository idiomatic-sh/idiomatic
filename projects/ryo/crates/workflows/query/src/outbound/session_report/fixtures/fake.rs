//! In-memory fake implementation of `SessionReportOutboundPort` for unit tests.

use super::super::interface::SessionReportOutboundPort;
use super::super::types::{FormattedSessionReport, RoundTally};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::sync::{Mutex, PoisonError};

/// Local zero-cost `Instruments` implementation for `session_report` unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoopInstruments;

impl Instruments for NoopInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Genuine in-memory fake of [`SessionReportOutboundPort`] capturing every submitted [`RoundTally`].
#[derive(Debug, Default)]
pub(crate) struct SessionReportFake {
    /// Recorded tallies in submission order.
    rounds: Mutex<Vec<RoundTally>>,
}

impl SessionReportFake {
    /// Returns a cloned snapshot of all recorded round tallies.
    pub(crate) fn recorded(&self) -> Vec<RoundTally> {
        self.rounds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl SessionReportOutboundPort for SessionReportFake {
    fn round(&self, tally: &RoundTally) {
        self.rounds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(tally.clone());
    }

    fn report(&self) -> FormattedSessionReport {
        FormattedSessionReport::Silent
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
