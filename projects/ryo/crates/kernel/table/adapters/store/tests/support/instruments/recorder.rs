//! Local `Instruments` recorder tracking enters, leaves, outcomes and event order.

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_store::tables::types::StorePoint;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// One recorded enter/leave/outcome event in chronological order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// Entering a store measurement point.
    Enter(PointName),
    /// Leaving a store measurement point.
    Leave(PointName),
    /// Recording an outcome at a fallible store measurement point.
    Outcome(PointName, OutcomeName),
}

/// Shared log of counts and ordered events recorded by `LocalInstruments`.
#[derive(Default)]
struct Book {
    /// `(enters, leaves)` per `PointName`.
    counts: HashMap<PointName, (usize, usize)>,
    /// Recorded outcomes per `PointName`.
    outcomes: HashMap<PointName, Vec<OutcomeName>>,
    /// Chronological event sequence.
    events: Vec<Event>,
}

/// Private local `Instruments` mock for `ryo_store` integration tests.
#[derive(Clone, Default)]
pub(crate) struct LocalInstruments {
    /// Shared recording book across clones handed to the pool and store factory.
    book: Arc<Mutex<Book>>,
}

impl LocalInstruments {
    /// Returns `(enters, leaves)` for `point`.
    pub(crate) fn pair(&self, point: StorePoint) -> (usize, usize) {
        let key: PointName = point.into();
        self.book
            .lock()
            .expect("lock instruments book")
            .counts
            .get(&key)
            .copied()
            .unwrap_or((0, 0))
    }

    /// Returns recorded outcomes for `point`.
    pub(crate) fn outcomes(&self, point: StorePoint) -> Vec<OutcomeName> {
        let key: PointName = point.into();
        self.book
            .lock()
            .expect("lock instruments book")
            .outcomes
            .get(&key)
            .cloned()
            .unwrap_or_default()
    }

    /// Returns a snapshot of chronological events recorded so far.
    pub(crate) fn events(&self) -> Vec<Event> {
        self.book
            .lock()
            .expect("lock instruments book")
            .events
            .clone()
    }

    /// Clears all recorded events and counts.
    pub(crate) fn clear(&self) {
        let mut book = self.book.lock().expect("lock instruments book");
        book.counts.clear();
        book.outcomes.clear();
        book.events.clear();
    }
}

impl Instruments for LocalInstruments {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        let mut book = self.book.lock().expect("lock instruments book");
        book.counts.entry(point).or_default().0 += 1;
        book.events.push(Event::Enter(point));
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        let mut book = self.book.lock().expect("lock instruments book");
        book.counts.entry(start).or_default().1 += 1;
        book.events.push(Event::Leave(start));
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let mut book = self.book.lock().expect("lock instruments book");
        book.outcomes.entry(point).or_default().push(outcome);
        book.events.push(Event::Outcome(point, outcome));
    }
}
