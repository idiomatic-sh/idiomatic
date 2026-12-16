//! Publish a ready base table according to its ownership and row count.
use crate::operator_catalog::collections::operators::base::types::BaseTable;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::{Count, RowCount};
use std::cell::OnceCell;

/// Publish a ready base table according to its ownership and row count.
pub(crate) trait BaseKernelServicePort {
    /// Cover the ownership decision and the subsequent publication.
    #[must_use = "hold the guard through publication"]
    fn base_span(&self) -> impl Drop + '_;
    /// Choose how to publish a ready base table from its ownership and row count.
    fn finish_base<T>(
        &self,
        slot: OnceCell<T>,
        rows: RowCount,
        mark: Count,
        temporaries: Count,
    ) -> Result<BaseTable<T>, OperatorFault>;
}
