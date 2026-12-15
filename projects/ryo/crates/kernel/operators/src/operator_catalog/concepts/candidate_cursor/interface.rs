//! Advance the active scan without copying its current row.
#[cfg(test)]
use crate::operator_catalog::concepts::select_execution::schema::PairDirection;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{RowHit, RowNumber};

/// Advance the active scan without copying its current row.
pub(crate) trait CandidateCursorServicePort {
    /// Inspect the chosen drive side of a pair scan.
    #[cfg(test)]
    fn pair_direction(&self) -> Option<PairDirection>;
    /// Advance to the next candidate tuple, honoring probed early-break on `RowHit::Hit`.
    fn next_candidate(
        &mut self,
        previous_hit: RowHit,
    ) -> Result<Option<&[RowNumber]>, OperatorFault>;
}
