//! The default adapter for runs without measurement.

use super::interface::Instruments;
use super::types::{OutcomeName, PointName, RowsIn, RowsOut, Unmeasured};

/// The zero-sized measurement adapter.
#[derive(Clone, Copy, Debug, Default)]
pub struct InstrumentsService;

pub use InstrumentsService as InstrumentsOff;

impl InstrumentsService {
    /// Constructs an adapter that discards every observation.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Instruments for InstrumentsService {
    type Start = Unmeasured;

    #[inline]
    fn enter(&self, _point: PointName) -> Self::Start {
        Unmeasured
    }

    #[inline]
    fn leave(&self, _start: Self::Start, _rows_in: RowsIn, _rows_out: RowsOut) {}

    #[inline]
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}
