//! Use indexed syntax rows for a bound select.
use super::schema::BucketedScan;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::steps::types::SourceOrdinal;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Select syntax rows through kind or field postings.
pub(crate) trait NativeKeyedServicePort {
    /// Read a single select source directly via native `ids_of_kind`/`ids_of_field` buckets when eligible.
    fn select_bucket<'t, D, S, P, R>(
        &self,
        run: &mut Evaluation<'_, D, S, P, R>,
        ordinal: SourceOrdinal,
        condition: &Scalar,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<BucketedScan<'t, S>, OperatorFault>
    where
        S: Tables + 't,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}
