//! Bind a select planner and open candidate scans on one worker.
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::arguments::types::ProbeMark;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{Count, KeyReach, RowHit, RowNumber, TableRead};

/// Bind the general candidate plan and open its scanner for the worker's current inputs.
/// A specialized pair join or a native bucket can supply rows independently.
/// Their eligibility checks inspect the original predicate, even for a full-scan plan.
pub(crate) trait SelectExecution {
    /// Cursor state that borrows only the current tables.
    type Scan<'a, S>: CandidateRows
    where
        S: TableRead + 'a;

    /// Select the candidate source for one complete predicate.
    fn plan_candidates(&self, condition: &Scalar, sources: Count) -> Candidates;
    /// Bind one input set and its reach metadata to that plan.
    fn open_candidates<'a, S>(
        &self,
        candidates: &Candidates,
        probe: &ProbeMark,
        inputs: &'a [S],
        reaches: [KeyReach; 2],
        phase: crate::kernels::concepts::band::schema::PairPhase,
    ) -> Result<Self::Scan<'a, S>, OperatorFault>
    where
        S: TableRead;
}

/// Advance a borrowed scan, respecting the previous hit for early termination.
pub(crate) trait CandidateRows {
    /// Yield the next row tuple or exhaustion.
    fn next_candidate(
        &mut self,
        previous_hit: RowHit,
    ) -> Result<Option<&[RowNumber]>, OperatorFault>;
}

/// Access the execution policy chosen for this worker.
pub(crate) trait SelectWorker {
    /// Reader used for both planning and opening candidate scans.
    fn select_execution(&self) -> &impl SelectExecution;
}
