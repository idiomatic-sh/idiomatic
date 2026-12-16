//! Bind a predicate and its probe policy to the selected input readers.
use super::interface::CandidateCursorServicePort;
use super::service::CandidateCursorService;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::{PairDirection, ProbeMode};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::KeyReach;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Retain the caller's source cursors and any borrowed postings for this scan.
pub(in crate::operator_catalog::concepts) fn new<'a, S>(
    inputs: &'a [S],
    candidates: &Candidates,
    mode: ProbeMode,
    direction: PairDirection,
    reaches: [KeyReach; 2],
    phase: PairPhase,
) -> Result<impl CandidateCursorServicePort + 'a + use<'a, S>, OperatorFault>
where
    S: TableRead,
{
    CandidateCursorService::new(inputs, candidates, mode, direction, reaches, phase)
}
