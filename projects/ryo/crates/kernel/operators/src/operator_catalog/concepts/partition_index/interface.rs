//! Group rows by the values of a partition key.
use ryo_table::{CellWord, ColumnRead, RowNumber};

/// Group rows by the values of a partition key.
pub(crate) trait PartitionIndex {
    /// Clear the former file while retaining the reusable bucket allocation.
    fn clear_partitions(&mut self);
    /// Resolve collisions by rereading both rows through the declared partition columns.
    fn enter_partition(&mut self, columns: &[impl ColumnRead], row: RowNumber) -> RowNumber;
    /// Read an externally supplied seed without manufacturing an owned key for it.
    fn lookup_partition(
        &self,
        columns: &[impl ColumnRead],
        values: &[CellWord],
    ) -> Option<RowNumber>;
}
