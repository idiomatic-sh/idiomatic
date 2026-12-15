//! Publish a ready base table according to its ownership and row count.
use crate::operator_catalog::collections::operators::base::types::BaseTable;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{Count, RowCount};
use std::cell::OnceCell;

/// Publish a ready base table according to its ownership and row count.
pub(crate) trait BaseKernelServicePort {
    /// Publish a ready base table according to its ownership and row count.
    fn finish_base<T>(
        &self,
        slot: OnceCell<T>,
        rows: RowCount,
        mark: Count,
        temporaries: Count,
        publish: impl FnOnce(BaseTable<T>),
    ) -> Result<(), OperatorFault>;
}
