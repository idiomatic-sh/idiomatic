//! The `fact_reader` contract.
use crate::fact_reader::types::FactSource;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Read a relation on demand through the provider bound to the current worker.
pub trait FactReaderServicePort<S: Tables> {
    /// Reuse a completed fill or perform and measure the initial acquisition.
    ///
    /// # Errors
    /// Reports fill errors, missing facts and invalid shapes or occupied loan slots.
    fn read_fact<'t>(
        self,
        source: FactSource<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<S::Reader<'t>, OperatorFault>
    where
        S: 't;
}
