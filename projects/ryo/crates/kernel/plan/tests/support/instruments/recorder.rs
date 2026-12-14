//! Local `Instruments` recorder capturing ordered Enter, Leave, and Outcome events.

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::sync::{Arc, Mutex};

/// One ordered instrumentation event observed during a public plan call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// Entering a measuring point.
    Enter(String),
    /// Leaving a measuring point with its recorded row counts.
    Leave {
        /// Point name paired with the entered token.
        point: String,
        /// `(name, value)` count pairs reported at leave.
        counts: Vec<(String, u64)>,
    },
    /// Recording a decision outcome at a point.
    Outcome {
        /// Point name.
        point: String,
        /// Outcome spelling (`accepted` or `refused`).
        outcome: String,
    },
}

/// Thread-safe event log implementing [`Instruments`].
#[derive(Clone, Debug, Default)]
pub(crate) struct EventLog {
    /// Ordered events and active point stack.
    inner: Arc<Mutex<LogState>>,
}

/// Internal state of [`EventLog`].
#[derive(Debug, Default)]
struct LogState {
    /// Recorded events in exact emission order.
    events: Vec<Event>,
    /// Active point names indexed by token.
    tokens: Vec<String>,
}

impl EventLog {
    /// Return a snapshot of all recorded events.
    pub(crate) fn events(&self) -> Vec<Event> {
        self.inner.lock().expect("event log lock").events.clone()
    }
}

impl Instruments for EventLog {
    type Start = usize;

    fn enter(&self, point: PointName) -> Self::Start {
        let mut state = self.inner.lock().expect("event log lock");
        let name = <&'static str>::from(point).to_owned();
        let token = state.tokens.len();
        state.tokens.push(name.clone());
        state.events.push(Event::Enter(name));
        token
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let mut state = self.inner.lock().expect("event log lock");
        let point = state.tokens[start].clone();
        let recorded = counts
            .iter()
            .map(|count| {
                (
                    <&'static str>::from(count.name).to_owned(),
                    u64::from(count.value),
                )
            })
            .collect();
        state.events.push(Event::Leave {
            point,
            counts: recorded,
        });
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let mut state = self.inner.lock().expect("event log lock");
        state.events.push(Event::Outcome {
            point: <&'static str>::from(point).to_owned(),
            outcome: <&'static str>::from(outcome).to_owned(),
        });
    }
}

/// Recorder whose clones start independent traces. An accidental kit clone loses child events.
pub(crate) struct IsolatedRecorder(pub EventLog);

impl Clone for IsolatedRecorder {
    fn clone(&self) -> Self {
        Self(EventLog::default())
    }
}

impl Instruments for IsolatedRecorder {
    type Start = usize;

    fn enter(&self, point: PointName) -> Self::Start {
        self.0.enter(point)
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        self.0.leave(start, counts);
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.0.outcome(point, outcome);
    }
}
