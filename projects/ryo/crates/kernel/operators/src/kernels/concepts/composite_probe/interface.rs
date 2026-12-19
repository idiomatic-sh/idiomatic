//! Compare ordered composite key projections.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{RowCount, RowHit, RowNumber};

/// Probe an ordered pair of borrowed composite key projections.
pub trait CompositeProbeServicePort {
    /// Compare all cells, including when two distinct keys have the same hash.
    fn key_match(&self, left_row: RowNumber, right_row: RowNumber) -> RowHit;
    /// Index the right table and stream unmatched rows of the left suffix.
    ///
    /// # Errors
    /// Returns a fault if a row number does not fit the physical table address space.
    fn unmatched_against_right(
        self,
        left: RowCount,
        right: RowCount,
        start_row: RowNumber,
    ) -> Result<impl Iterator<Item = RowNumber>, OperatorFault>;
    /// Group the left suffix and scan until every distinct key has matched.
    ///
    /// # Errors
    /// Returns an error if the key count exceeds the addressable range.
    fn unmatched_left_groups(
        self,
        left: RowCount,
        right: RowCount,
        start_row: RowNumber,
    ) -> Result<impl Iterator<Item = RowNumber>, OperatorFault>;
}
