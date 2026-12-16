//! Commit or discard the output of a lazy worker.
use super::schema::LazyWriter;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// End a worker write without requiring an empty physical table.
pub(crate) trait WritersServicePort {
    /// Finalize a [`LazyWriter`], releasing any partially written table on error and returning `Ok(None)`
    /// without touching `Tables::write` or `Tables::release` when zero rows were emitted.
    fn finish_lazy<S>(
        &self,
        lazy: LazyWriter<'_, S>,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Option<S::Table>, OperatorFault>
    where
        S: Tables;
}
