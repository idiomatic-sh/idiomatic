//! Quiet `Instruments` test double for `ryo_markdown` unit tests.

use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};

/// Quiet `Instruments` implementation for unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        debug_assert!(
            !<&str>::from(point).is_empty(),
            "point name must be non-empty"
        );
    }

    fn leave(&self, (): Self::Start, counts: &[MeasurementCount]) {
        debug_assert!(
            counts
                .iter()
                .all(|count| !<&str>::from(count.name).is_empty()),
            "measurement count name must be non-empty"
        );
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        debug_assert!(
            !<&str>::from(point).is_empty(),
            "point name must be non-empty"
        );
        debug_assert!(
            !<&str>::from(outcome).is_empty(),
            "outcome name must be non-empty"
        );
    }
}
