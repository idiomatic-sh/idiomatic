//! Minimal `QuietKit` instruments double for unit tests.

use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};

/// Quiet `Instruments` implementation for unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let PointName { .. } = point;
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let () = start;
        debug_assert!(counts.len() < usize::MAX, "counts slice must be valid");
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let PointName { .. } = point;
        let OutcomeName { .. } = outcome;
    }
}
