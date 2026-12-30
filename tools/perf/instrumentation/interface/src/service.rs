use crate::{Instruments, MeasurementCount, OutcomeName, PointName, Unmeasured};

/// The default zero-sized instrument. Its methods retain no state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Off;

impl Instruments for Off {
    type Start = Unmeasured;
    const COUNTS: bool = false;

    #[inline]
    fn enter(&self, _: PointName) -> Self::Start {
        Unmeasured
    }

    #[inline]
    fn leave(&self, _: Self::Start, _: &[MeasurementCount]) {}

    #[inline]
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}
