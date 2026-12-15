//! Publish a ready base table according to its ownership and row count.
use crate::operator_catalog::errors::OperatorFault;

/// Publish a ready base table according to its ownership and row count.
pub(crate) trait BaseKernelServicePort {
    /// Publish a ready base table according to its ownership and row count.
    fn finish_base<T>(
        &self,
        slot: std::cell::OnceCell<T>,
        rows: ryo_table::table::types::RowCount,
        mark: ryo_table::table::types::Count,
        temporaries: ryo_table::table::types::Count,
        publish: impl FnOnce(crate::operator_catalog::collections::operators::base::types::BaseTable<T>),
    ) -> Result<(), OperatorFault>;
}
