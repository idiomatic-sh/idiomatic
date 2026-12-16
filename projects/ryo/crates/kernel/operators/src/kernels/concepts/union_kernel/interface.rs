//! Append and deduplicate aligned materialized inputs.
use crate::operator_catalog::collections::operators::union::types::UnionColumns;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::RowNumber;

/// Append and deduplicate aligned materialized inputs.
pub trait UnionKernelServicePort {
    /// Store-specific output schema prepared for the worker.
    type Prepared;
    /// Deduplicated worker table.
    type Table;
    /// Append the bound readers in encounter order and deduplicate complete rows once.
    ///
    /// # Errors
    /// Return the store or column error if the inputs cannot be combined.
    fn union(
        self,
        prepared: &Self::Prepared,
        layout: UnionColumns<'_>,
        numbers: &mut Vec<RowNumber>,
    ) -> Result<Self::Table, OperatorFault>;
}
