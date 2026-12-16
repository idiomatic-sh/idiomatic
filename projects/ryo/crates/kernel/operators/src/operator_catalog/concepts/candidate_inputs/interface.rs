//! Validate the source readers and bind the probe policy before cursor construction.
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::candidate_cursor::schema::BoundScan;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::KeyReach;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Validate the source readers and bind the probe policy before cursor construction.
pub(crate) trait CandidateInputsServicePort<S: TableRead> {
    /// Resolve arity, driver order and key reach for one predicate.
    fn open_candidates_with_reach<'q>(
        &self,
        candidates: &'q Candidates,
        probe: &ProbeMark,
        reaches: [KeyReach; 2],
        phase: PairPhase,
    ) -> Result<BoundScan<'_, 'q, S>, OperatorFault>;
}
