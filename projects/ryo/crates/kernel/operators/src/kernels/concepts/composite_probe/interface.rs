//! Compare ordered composite key projections.
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{RowHit, RowNumber};

/// Probe an ordered pair of borrowed composite key projections.
pub(crate) trait CompositeProbeServicePort {
    /// Compare all cells, including when two distinct keys have the same hash.
    fn key_match(&self, left_row: RowNumber, right_row: RowNumber) -> RowHit;
    /// Index the right table and stream unmatched rows of the left suffix.
    fn unmatched_against_right(
        self,
        left: RowNumbers,
        right: RowNumbers,
        start_row: RowNumber,
    ) -> impl Iterator<Item = RowNumber>;
    /// Group the left suffix and scan until every distinct key has matched.
    fn unmatched_left_groups(
        self,
        left: RowNumbers,
        right: RowNumbers,
        start_row: RowNumber,
    ) -> Result<impl Iterator<Item = RowNumber>, OperatorFault>;
}
