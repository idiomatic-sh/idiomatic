//! The `input_store` contract.
use crate::fact_reader::types::FactSource;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::FactRows;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Open acquired handles using the physical reader of the selected store.
pub(crate) trait InputStoreServicePort: Tables + Sized {
    /// Retain the acquired handle once for the entire lifetime of its reader.
    fn read_held<'t>(
        &self,
        slot: &'t OnceCell<Self::Table>,
        table: Self::Table,
    ) -> Result<Self::Reader<'t>, OperatorFault>
    where
        Self: 't;
    /// Verify an already filled relation against the declared shape.
    fn read_filled_fact<'t>(
        &self,
        source: FactSource<'_>,
        slot: &'t OnceCell<Self::Table>,
        facts: FactRows<Self::Table>,
    ) -> Result<Self::Reader<'t>, OperatorFault>
    where
        Self: 't;
}
