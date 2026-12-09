//! Thread-safe `Instruments` recorder (`PointLog`) tracking enters, leaves, and outcomes.

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use std::sync::{Arc, Mutex};

/// One recorded measuring point's enter and leave totals.
struct PointCount {
    /// Measuring point identifier.
    point: PointName,
    /// Number of `enter` calls observed.
    enters: usize,
    /// Number of `leave` calls observed.
    leaves: usize,
}

/// One recorded measuring point's outcome list.
struct PointOutcomes {
    /// Measuring point identifier.
    point: PointName,
    /// Outcomes emitted in chronological order.
    values: Vec<OutcomeName>,
}

/// Shared recording book held behind `Arc<Mutex<Book>>`.
#[derive(Default)]
struct Book {
    /// Enter/leave tallies in first-seen order.
    counts: Vec<PointCount>,
    /// Emitted outcomes in first-seen order.
    outcomes: Vec<PointOutcomes>,
}

/// Thread-safe `Instruments` recorder used across `ryo_engine` contract suites.
#[derive(Clone, Default)]
pub(crate) struct PointLog {
    /// Shared recording book across clones handed to engine services.
    book: Arc<Mutex<Book>>,
}

impl PointLog {
    /// Returns `(enters, leaves)` recorded for `point_name`.
    pub(crate) fn pair(&self, point_name: &str) -> (usize, usize) {
        let book = self.book.lock().expect("lock point log");
        book.counts
            .iter()
            .find(|entry| <&str>::from(entry.point) == point_name)
            .map_or((0_usize, 0_usize), |entry| (entry.enters, entry.leaves))
    }

    /// Asserts every recorded point across the entire run had balanced enters and leaves.
    pub(crate) fn assert_all_balanced(&self) {
        let book = self.book.lock().expect("lock point log");
        assert!(
            !book.counts.is_empty(),
            "PointLog must record at least one measuring point"
        );
        for entry in &book.counts {
            assert_eq!(
                entry.enters,
                entry.leaves,
                "point `{}` had unbalanced enters ({}) vs leaves ({})",
                <&str>::from(entry.point),
                entry.enters,
                entry.leaves,
            );
        }
    }
}

impl Instruments for PointLog {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        let mut book = self.book.lock().expect("lock point log");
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
        let mut book = self.book.lock().expect("lock point log");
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
        let mut book = self.book.lock().expect("lock point log");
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
