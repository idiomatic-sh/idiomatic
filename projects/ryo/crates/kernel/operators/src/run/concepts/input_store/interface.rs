//! The `input_store` contract.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::inputs::types::FactSource;
use crate::run::types::{FactRows, WorkerStorage};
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
    /// Record a successful fill and invalidate stale empty-dependency checks as needed.
    fn read_new_fact<'t>(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        source: FactSource<'_>,
        slot: &'t OnceCell<Self::Table>,
        facts: FactRows<Self::Table>,
    ) -> Result<Self::Reader<'t>, OperatorFault>
    where
        Self: 't;
}
