//! Resolve graph partitions through the source cursors bound for one scan.
use crate::kernels::concepts::partitions::schema::Partitions;
use ryo_table::table::types::{CellWord, RowNumber};

/// A partition is represented by the first row with matching key cells.
pub(crate) trait PartitionKeysServicePort {
    /// Return the first row, inserting this row when its partition is new.
    fn enter_partition(&self, partitions: &mut Partitions, row: RowNumber) -> RowNumber;
    /// Find a supplied key without inserting a new partition.
    fn lookup_partition(&self, partitions: &Partitions, values: &[CellWord]) -> Option<RowNumber>;
}
