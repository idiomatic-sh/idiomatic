//! Prepare worker table shapes and open writers for output and temporary rows.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::{NodeTable, TableHandle};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Allocate and finish worker outputs using retained, deduplicated shapes.
pub(crate) trait WriterStoreServicePort: Tables + Sized {
    /// Retain populated output for its consumer. Recycle an opened empty table immediately.
    /// Every store uses this ownership rule. The selected store controls reads and recycling.
    #[must_use = "install the published table in the current output slot"]
    fn publish_output(&mut self, value: Option<Self::Table>)
    -> NodeTable<TableHandle<Self::Table>>;
    /// Return a partial table to its writer's store when the operation refused it.
    fn finish_output(
        &mut self,
        writer: Self::Writer,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault>;
}
