//! Record the calls a generic consumer makes through the public adapter.
use ryo_measure::{Instruments, OutcomeName, PointName, RowsIn, RowsOut};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Event {
    Enter(PointName),
    Outcome(PointName, OutcomeName),
    Leave(PointName, RowsIn, RowsOut),
}

#[derive(Clone, Default)]
pub(crate) struct Recorder(Arc<Mutex<Vec<Event>>>);

impl Recorder {
    pub(crate) fn events(&self) -> Vec<Event> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn append(&self, event: Event) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event);
    }
}

impl Instruments for Recorder {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        self.append(Event::Enter(point));
        point
    }

    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut) {
        self.append(Event::Leave(start, rows_in, rows_out));
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.append(Event::Outcome(point, outcome));
    }
}
