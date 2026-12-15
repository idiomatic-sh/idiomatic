//! Open a cursor over the borrowed source tables.
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::candidate_cursor::interface::CandidateCursorServicePort;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::KeyReach;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Open a cursor over the borrowed source tables.
pub(crate) trait CandidateInputsServicePort<S: TableRead> {
    /// Open a candidate scanner for the bound predicate, probe policy, and source key reach.
    fn open_candidates_with_reach(
        &self,
        candidates: &Candidates,
        probe: &ProbeMark,
        reaches: [KeyReach; 2],
        phase: PairPhase,
    ) -> Result<impl CandidateCursorServicePort + '_, OperatorFault>;
}
