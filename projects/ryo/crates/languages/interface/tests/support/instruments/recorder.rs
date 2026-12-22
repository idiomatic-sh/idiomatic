//! Local `Instruments` recorder (`PointLog`) tracking enters, leaves, and outcomes.

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::sync::{Arc, RwLock};

/// One recorded point's enter and leave counts.
struct PointCount {
    /// Measured point name.
    point: PointName,
    /// Number of enters observed.
    enters: usize,
    /// Number of leaves observed.
    leaves: usize,
}

/// One recorded point's outcome list.
struct PointOutcomes {
    /// Measured point name.
    point: PointName,
    /// Outcomes recorded in emission order.
    values: Vec<OutcomeName>,
}

/// Shared deterministic log of counts and outcomes recorded by `PointLog`.
#[derive(Default)]
struct Book {
    /// Per-point enter/leave counts in first-seen order.
    counts: Vec<PointCount>,
    /// Per-point outcome sequences in first-seen order.
    outcomes: Vec<PointOutcomes>,
}

/// Thread-safe `Instruments` recorder used by `ryo_language` contract tests.
#[derive(Clone, Default)]
pub(crate) struct PointLog {
    /// Shared recording book across clones handed to walks, projects, and ports.
    book: Arc<RwLock<Book>>,
}

impl PointLog {
    /// Returns `(enters, leaves)` recorded for `point`.
    pub(crate) fn pair(&self, point: PointName) -> (usize, usize) {
        let book = self.book.read().expect("lock point log");
        book.counts
            .iter()
            .find(|entry| entry.point == point)
            .map_or((0_usize, 0_usize), |entry| (entry.enters, entry.leaves))
    }

    /// Returns recorded outcomes for `point` in emission order.
    pub(crate) fn outcomes(&self, point: PointName) -> Vec<OutcomeName> {
        let book = self.book.read().expect("lock point log");
        book.outcomes
            .iter()
            .find(|entry| entry.point == point)
            .map(|entry| entry.values.clone())
            .unwrap_or_default()
    }

    /// Asserts that every recorded point across the entire run had balanced enters and leaves.
    pub(crate) fn assert_all_balanced(&self) {
        let book = self.book.read().expect("lock point log");
        for entry in &book.counts {
            assert_eq!(
                entry.enters, entry.leaves,
                "point {:?} had unbalanced enters ({}) vs leaves ({})",
                entry.point, entry.enters, entry.leaves,
            );
        }
    }
}

impl Instruments for PointLog {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        let mut book = self.book.write().expect("lock point log");
        if let Some(entry) = book.counts.iter_mut().find(|entry| entry.point == point) {
            entry.enters += 1_usize;
        } else {
            book.counts.push(PointCount {
                point,
                enters: 1_usize,
                leaves: 0_usize,
            });
        }
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        let mut book = self.book.write().expect("lock point log");
        if let Some(entry) = book.counts.iter_mut().find(|entry| entry.point == start) {
            entry.leaves += 1_usize;
        } else {
            book.counts.push(PointCount {
                point: start,
                enters: 0_usize,
                leaves: 1_usize,
            });
        }
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let mut book = self.book.write().expect("lock point log");
        if let Some(entry) = book.outcomes.iter_mut().find(|entry| entry.point == point) {
            entry.values.push(outcome);
        } else {
            book.outcomes.push(PointOutcomes {
                point,
                values: vec![outcome],
            });
        }
    }
}
