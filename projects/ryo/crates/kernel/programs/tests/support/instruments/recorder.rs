//! Local [`instrumentation::Instruments`] recorder capturing entries, exits, counts, and outcomes.
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use instrumentation::OutcomeName;
use instrumentation::PointName;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;

/// One recorded instrumentation event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// Entering a named measurement point.
    Enter(PointName),
    /// Leaving a named measurement point with counts.
    Leave(PointName, Vec<MeasurementCount>),
    /// Recording a typed outcome at a point.
    Outcome(PointName, OutcomeName),
}

/// Thread-safe event log shared across clones of the injected kit.
#[derive(Clone, Default)]
pub(crate) struct Recorder {
    /// Ordered event log.
    events: Arc<Mutex<Vec<Event>>>,
}

impl Recorder {
    /// Return a cloned snapshot of all recorded events.
    pub(crate) fn snapshot(&self) -> Vec<Event> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Instruments for Recorder {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Event::Enter(point));
        point
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Event::Leave(start, counts.to_vec()));
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Event::Outcome(point, outcome));
    }
}
