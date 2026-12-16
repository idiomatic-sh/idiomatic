//! Advance the active scan without copying its current row.
use ryo_table::table::types::{RowHit, RowNumber};

/// Advance the active scan without copying its current row.
pub(crate) trait CandidateCursorServicePort {
    /// Advance to the next candidate tuple, honoring probed early-break on `RowHit::Hit`.
    fn next_candidate(&mut self, previous_hit: RowHit) -> Option<&[RowNumber]>;
}
