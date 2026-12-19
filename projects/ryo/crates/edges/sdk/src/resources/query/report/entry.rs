//! Apply the selected round filter before recording or emitting each tally.

use super::connections::{self, SessionHistory};
use super::interface::{ReportDelivery, ReportEntryServicePort};
use super::schemas;
use super::types::{
    ReportPoint, ReportSinkSpec, RoundPolicy, RoundTally, SessionReportBytes, TallyDelivery,
};
use instrumentation::{Instruments, OutcomeName, PointName};
use ryo_query::inbound::use_cases::query::types::SessionReportSelection;
use std::sync::{Arc, Mutex, PoisonError};

/// A bound reporting mode, round filter, retained history, and measurement kit.
#[derive(Clone)]
pub(super) struct ReportEntryService<I> {
    /// Built-in sink behavior selected at construction.
    spec: ReportSinkSpec,
    /// Determines whether empty rounds are meaningful for this sink.
    policy: RoundPolicy,
    /// Retained history buffer for `CHECK_SESSION live` reporting.
    history: Arc<Mutex<SessionHistory>>,
    /// Measurement kit injected at construction.
    instruments: I,
}

impl<I: Instruments> ReportEntryService<I> {
    /// Bind the selected sink mode, filter policy, and measurement kit for this session.
    pub(super) fn new(spec: ReportSinkSpec, policy: RoundPolicy, instruments: I) -> Self {
        Self {
            spec,
            policy,
            history: Arc::new(Mutex::new(SessionHistory::default())),
            instruments,
        }
    }
}

impl<I: Instruments> ReportEntryServicePort for ReportEntryService<I> {
    fn report(&self, tally: &RoundTally) -> ReportDelivery {
        match schemas::read(self.policy, tally.calls) {
            Ok(_calls) => {
                let point = PointName::from(ReportPoint::Round);
                let start = self.instruments.enter(point);
                let mut guard = self.history.lock().unwrap_or_else(PoisonError::into_inner);
                let outcome = connections::record_round(&self.spec, &mut guard, tally);
                drop(guard);
                self.instruments.outcome(point, OutcomeName::from(outcome));
                self.instruments.leave(start, &[]);
                ReportDelivery::Forwarded
            }
            Err(_empty) => ReportDelivery::Filtered,
        }
    }

    fn render_lines(&self) -> SessionReportBytes {
        self.instruments.measure(ReportPoint::Write.into(), || {
            let guard = self.history.lock().unwrap_or_else(PoisonError::into_inner);
            connections::format_session_lines(&guard)
        })
    }

    fn session_report_selection(&self) -> SessionReportSelection {
        self.spec.workflow_selection()
    }

    fn tally_delivery(&self) -> TallyDelivery {
        self.spec.tally_delivery()
    }
}
