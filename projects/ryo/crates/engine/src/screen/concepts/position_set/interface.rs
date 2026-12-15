//! Membership and set algebra for witness positions.

use crate::screen::concepts::witness_run::types::BitHit;
use ryo_table::table::types::{Count, Position};

/// Membership and set algebra for witness positions.
pub(crate) trait PositionSet {
    /// Marks `position` present in the bitset.
    fn insert_position(&mut self, position: Position);
    /// Tests whether `position` is set in the bitset.
    #[must_use = "Inspect containment to test membership in a witness node set."]
    fn contains_position(&self, position: Position) -> BitHit;
    /// Reports whether any position is set in the bitset.
    #[must_use = "Check occupancy to decide whether a witness domain is empty."]
    fn has_any(&self) -> BitHit;
    /// Counts the number of set positions in the bitset.
    #[must_use = "Compare popcounts to choose the cheaper direction for lazy neighbor checks."]
    fn popcount(&self) -> Count;
    /// Computes the intersection of two bitsets.
    #[must_use = "Use the intersected WitnessBitMask as the result of Domain::Both."]
    fn intersect(&self, other: &Self) -> Self;
    /// Computes the union of two bitsets.
    #[must_use = "Use the unioned WitnessBitMask as the result of Domain::Either."]
    fn unite(&self, other: &Self) -> Self;
}
