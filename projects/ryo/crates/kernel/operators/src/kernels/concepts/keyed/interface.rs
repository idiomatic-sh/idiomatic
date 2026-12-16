//! Evaluate keyed producer plans on the current file.
use super::schema::{PairEquijoinColumns, PairTarget, ProbeEligibility, ProbePlan, ProbeTarget};
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::run::types::RunPhase;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select how a worker recognizes restricted producers across scans.
pub trait KeyedServicePort {
    /// Recorder retained by this worker.
    type Kit: Instruments;
    /// Expose the selected recorder for the current scan.
    fn observer(&self) -> &Self::Kit;
    /// Borrow the current tables and the partition policy chosen by the caller.
    type Probe<'a, S, B>: KeyedProbeServicePort<S>
        + From<(&'a Self, &'a FileBuffers<S>, &'a B)>
        + 'a
    where
        Self: 'a,
        S: Tables + 'a,
        B: PartitionBindingServicePort + 'a;
}

/// Identify restricted producers using the bound worker's table store.
pub trait KeyedProbeServicePort<S: Tables> {
    /// Check whether the right side of an antijoin admits keyed restriction for `left`.
    ///
    /// # Errors
    /// Returns a fault if the referenced plan or input is missing.
    fn probe_target<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        owner: PlanNodeId,
        arguments: &AntijoinArguments,
        left: &S::Table,
    ) -> Result<ProbePlan<ProbeTarget<'a, S>>, OperatorFault>;
    /// Extract oriented non-`File` equijoin columns `(kept, partner)` for a two-source `Select`.
    fn pair_equijoin_columns(
        &self,
        candidates: &Candidates,
        partner: SourceOrdinal,
        source_shapes: &[Shape],
    ) -> ProbePlan<PairEquijoinColumns>;
    /// Check whether derived producer `target_id` supports keyed restriction on `target_col`.
    ///
    /// # Errors
    /// Returns a fault if the referenced plan or input is missing.
    fn pair_probe_target<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> Result<ProbePlan<PairTarget<'a>>, OperatorFault>;
    /// Decide whether keyed pushdown is eligible for the supplied driver size.
    ///
    /// # Errors
    /// Returns a fault if the referenced plan or input is missing.
    fn pair_probe_eligibility(
        &self,
        program: &PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> Result<ProbeEligibility, OperatorFault>;
}
