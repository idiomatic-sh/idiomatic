//! Publish a ready base table according to its ownership and row count.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::Publication;
use ryo_table::table::types::{Count, RowCount};
use std::cell::OnceCell;

/// Publish a ready base table in its worker's store.
pub trait BaseKernelServicePort {
    /// Table representation selected by the store.
    type Table;
    /// Promote newly produced temporaries and lend previously published tables.
    /// On failure leave temporaries above `mark` with the demand session,
    /// which releases them after both success and failure. Existing inputs
    /// remain owned by their original source.
    ///
    /// # Errors
    /// Return the source fault when no result is available.
    fn finish_base(
        self,
        slot: OnceCell<Self::Table>,
        rows: RowCount,
        mark: Count,
    ) -> Result<Publication<Self::Table>, OperatorFault>;
}
