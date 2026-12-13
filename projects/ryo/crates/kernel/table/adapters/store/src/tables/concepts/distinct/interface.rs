//! Row deduplication and unique-key enumeration.
use super::types::DistinctKeys;
use crate::tables::concepts::worker_room::interface::KeyScratch;
use crate::tables::concepts::worker_table::interface::FillColumns;
use crate::tables::concepts::worker_table::types::{TableStorage, WorkerTable};
use ryo_table::ColumnNumber;

/// Produce stable distinct rows and ordered keys.
pub(crate) trait Distinct<C: FillColumns> {
    /// Owner of the recyclable key buffers.
    type Scratch: KeyScratch;
    /// Keep the first row for each value.
    fn distinct(&self, table: WorkerTable<C>) -> WorkerTable<C>;
    /// Enumerate unique values of a column.
    fn distinct_keys_for(
        &self,
        storage: &TableStorage,
        column: ColumnNumber,
    ) -> DistinctKeys<Self::Scratch>;
}
