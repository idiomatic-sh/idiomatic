//! Evaluate keyed producer plans on the current file.
use super::schema::{PairEquijoinColumns, PairTarget, ProbeEligibility, ProbeTarget};
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::PreparedProgram;
use crate::run::types::RunPhase;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Identify restricted producers using the bound worker's table store.
pub(crate) trait KeyedServicePort<S: Tables> {
    /// Check whether the right side of an antijoin admits keyed restriction for `left`.
    fn probe_target<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        owner: PlanNodeId,
        arguments: &AntijoinArguments,
        left: &S::Table,
    ) -> Result<Option<ProbeTarget<'a, S>>, OperatorFault>;
    /// Extract oriented non-`File` equijoin columns `(kept, partner)` for a two-source `Select`.
    fn pair_equijoin_columns(
        &self,
        selection: &Selection,
        partner: SourceOrdinal,
        source_shapes: &[Shape],
    ) -> Option<PairEquijoinColumns>;
    /// Check whether derived producer `target_id` supports keyed restriction on `target_col`.
    fn pair_probe_target<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> Result<Option<PairTarget<'a>>, OperatorFault>;
    /// Decide whether keyed pushdown is eligible for the supplied driver size.
    fn pair_probe_eligibility(
        &self,
        program: &PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> Result<ProbeEligibility, OperatorFault>;
}
