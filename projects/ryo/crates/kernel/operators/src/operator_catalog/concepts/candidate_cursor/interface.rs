//! Advance the active scan without copying its current row.
use super::schema::{CandidatePlan, CandidateStep};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_table::table::types::RowHit;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Choose the physical scan implementation independently of query planning.
pub trait CandidateCursorServicePort {
    /// Recorder shared by all cursors opened on this worker.
    type Kit: Instruments;
    /// The observer supplied by the caller.
    fn observer(&self) -> &Self::Kit;
    /// Validate the candidate plan against the supplied readers before opening the cursor.
    type Scan<'a, 'q, S: TableRead + 'a>: TryFrom<(&'a [S], CandidatePlan<'q>), Error = OperatorFault>
    where
        Self: 'a;
    /// A cursor can retain the source readers after the candidate predicate is released.
    type CandidateCursor<'a, S: TableRead + 'a>: CandidateRowsServicePort
        + for<'q> From<(&'a Self, Self::Scan<'a, 'q, S>)>
        + 'a
    where
        Self: 'a;
}

/// Advance the active scan without copying its current row.
pub trait CandidateRowsServicePort {
    /// Advance to the next candidate tuple, honoring probed early-break on `RowHit::Hit`.
    fn next_candidate(&mut self, previous_hit: RowHit) -> CandidateStep<'_>;
}
