//! Positions certified by the screen for a single emit.

use crate::screen::types::Occupancy;
use ryo_table::table::types::Position;

/// Positions certified by the screen for a single emit.
pub trait ProvedNodes {
    /// Yields each position once, in ascending order.
    fn iter(&self) -> impl Iterator<Item = Position> + '_;

    /// Reports whether the set holds any position.
    #[must_use = "Inspect occupancy before preparing rows for an ExactCandidate verdict."]
    fn occupancy(&self) -> Occupancy;
}
