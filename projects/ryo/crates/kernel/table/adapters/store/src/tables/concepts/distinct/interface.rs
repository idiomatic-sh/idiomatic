//! Operations for distinct.
use super::types::DistinctKeys;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use crate::tables::concepts::worker_table::types::{TableStorage, WorkerTable};

use ryo_table::table::types::ColumnNumber;

/// Group rows by their cell values and retain first occurrences.
pub(crate) trait DistinctServicePort<C: WorkerTableServicePort> {
    /// Keep the first occurrence of each unique row in source order.
    fn distinct(&self, table: WorkerTable<C>) -> WorkerTable<C>;
    /// Enumerate sorted unique values of the selected column.
    fn distinct_keys_for(&self, storage: &TableStorage, column: ColumnNumber) -> DistinctKeys;
}
