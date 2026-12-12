//! Per-table reservation failures and one-pass observations on real file visits.

use ryo_language::{Count, Instruments, MeasurementCount, OutcomeName, PointName};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Local reservation script. Only the request size changes; the real Vec performs the refusal.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeyReservations {
    /// Override the class count in the real preflight for this table only.
    pub(crate) class_count: Option<Count>,
    /// Stage the next word with an impossible reservation after this many pushes.
    pub(crate) refuse_after: Option<usize>,
    /// Number of committed slots visible immediately before each attempted push.
    pub(crate) committed: Vec<usize>,
}

impl KeyReservations {
    /// Observe only an explicitly armed file.
    pub(crate) fn pending<Class>(&mut self, additional: Count, classes: &[Option<Class>]) -> Count {
        let Some(limit) = self.refuse_after else {
            return additional;
        };
        let attempt = self.committed.len();
        self.committed.push(classes.iter().flatten().count());
        if attempt == limit {
            Count::from(usize::MAX)
        } else {
            additional
        }
    }
}

/// Observe entry and exit on the worker's own pass, with no process-wide state.
#[derive(Clone, Debug)]
pub(crate) struct KeyObservation {
    point: PointName,
    preparation: PointName,
    events: Arc<AtomicUsize>,
}

impl KeyObservation {
    pub(crate) fn new(point: PointName) -> Self {
        Self {
            point,
            preparation: PointName::from(
                "ryo_python::domain::model::service::KeyTablePreparer.prepare_key_table",
            ),
            events: Arc::default(),
        }
    }
    pub(crate) fn check(&self) {
        assert_eq!(self.events.load(Ordering::SeqCst), 4);
    }
}

impl Instruments for KeyObservation {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        let slot = self.events.fetch_add(1, Ordering::SeqCst);
        assert_eq!([self.point, self.preparation].get(slot), Some(&point));
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let slot = self.events.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            [None, None, Some(self.preparation), Some(self.point)].get(slot),
            Some(&Some(start))
        );
        assert_eq!(counts.len(), 0);
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}
