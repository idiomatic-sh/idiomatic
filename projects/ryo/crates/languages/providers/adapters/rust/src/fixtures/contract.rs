//! Quiet instrument double for unit tests that do not inspect measurement points.

use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};

/// Measuring kit that records nothing, for tests that do not inspect points.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) {}

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}
