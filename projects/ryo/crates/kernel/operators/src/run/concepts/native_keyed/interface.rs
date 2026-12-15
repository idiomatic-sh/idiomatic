//! Use indexed syntax rows for a bound select.
use super::schema::BucketedScan;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::BoundCondition;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::steps::types::SourceOrdinal;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Select syntax rows through kind or field postings.
pub trait NativeKeyedServicePort {
    /// Read a single select source directly via native `ids_of_kind`/`ids_of_field` buckets when eligible.
    ///
    /// # Errors
    /// Returns the reader fault if a selected native bucket cannot be materialized.
    fn select_bucket<'t, D, S, P, R>(
        &self,
        run: &mut Evaluation<'_, D, S, P, R>,
        ordinal: SourceOrdinal,
        condition: BoundCondition<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<BucketedScan<S::Reader<'t>>, OperatorFault>
    where
        S: Tables + 't,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}
