//! Minimal `QuietKit` instruments double for unit tests.

use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};

/// Quiet `Instruments` implementation for unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _: PointName) -> Self::Start {}

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}
