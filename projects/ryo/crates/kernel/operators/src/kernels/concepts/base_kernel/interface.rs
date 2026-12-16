//! Publish a ready base table according to its ownership and row count.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::{NodeTable, TableHandle};
use ryo_table::table::types::{Count, RowCount};
use std::cell::OnceCell;

/// Publish a ready base table in its worker's store.
pub(crate) trait BaseKernelServicePort {
    /// Table representation selected by the store.
    type Table;
    /// Promote newly produced temporaries and lend previously published tables.
    fn finish_base(
        self,
        slot: OnceCell<Self::Table>,
        rows: RowCount,
        mark: Count,
    ) -> Result<NodeTable<TableHandle<Self::Table>>, OperatorFault>;
}
