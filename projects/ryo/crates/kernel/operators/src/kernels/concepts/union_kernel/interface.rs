//! Append and deduplicate aligned materialized inputs.
use crate::operator_catalog::collections::operators::union::types::{UnionColumns, UnionSource};
use crate::operator_catalog::errors::OperatorFault;

/// Append and deduplicate aligned materialized inputs.
pub(crate) trait UnionKernelServicePort {
    /// Append inputs in encounter order and deduplicate complete rows once.
    fn union<S>(
        &self,
        store: &mut S,
        prepared: &S::Prepared,
        sources: &[UnionSource<S::Reader<'_>>],
        layout: UnionColumns<'_>,
        numbers: &mut Vec<ryo_table::table::types::RowNumber>,
    ) -> Result<S::Table, OperatorFault>
    where
        S: ryo_table::worker_tables::interface::WorkerTablesServicePort;
}
