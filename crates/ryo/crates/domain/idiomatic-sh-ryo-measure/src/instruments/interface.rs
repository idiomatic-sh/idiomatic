//! Measurement operations supplied to Ryo services.

use super::types::{OutcomeName, PointName, RowsIn, RowsOut};

/// Observes named points across workers that share or clone an adapter.
pub trait Instruments: Clone + Send + Sync + 'static {
    /// The state carried from a point's entry to its exit.
    type Start;
    /// Starts an observation at the named point.
    fn enter(&self, point: PointName) -> Self::Start;
    /// Closes an observation on its originating thread, innermost first.
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut);
    /// Records one occurrence of an outcome at the named point.
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}
