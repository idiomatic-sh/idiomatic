//! Memoization of the first validated read on this worker.
use crate::fact_reader::types::FactSource;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::FactRows;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cell::OnceCell;

/// Track first fills on the worker that owns the acquired reader and its stop memo.
pub(in crate::fact_selection) trait FillAccountingServicePort {
    /// Store whose reader is tied to the acquired handle.
    type Store: WorkerTablesServicePort;
    /// Record a successful fill and invalidate stale empty-dependency checks as needed.
    fn read_new_fact<'t>(
        self,
        source: FactSource<'_>,
        slot: &'t OnceCell<<Self::Store as PackTablesServicePort>::Table>,
        facts: FactRows<<Self::Store as PackTablesServicePort>::Table>,
    ) -> Result<<Self::Store as WorkerTablesServicePort>::Reader<'t>, OperatorFault>
    where
        Self::Store: 't;
}
