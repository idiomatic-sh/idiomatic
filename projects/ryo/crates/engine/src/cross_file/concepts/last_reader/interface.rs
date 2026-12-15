//! The `last_reader` contract.

use super::types::ReaderItem;
use super::types::ReaderTracker;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Operations available to the cross-file coordinator.
pub(crate) trait LastReaderServicePort: Send + Sync {
    /// Counts readers per frontier slot and per carried block across all work items of the call.
    fn count_readers<S>(
        &self,
        items: &[ReaderItem<'_>],
        joined: &JoinedHandovers<S>,
    ) -> ReaderTracker
    where
        S: Tables;
    /// Atomically decrements reader counts for `work_index` and immediately releases every frontier
    /// and carried block whose count reaches zero. Safe to invoke concurrently across shards.
    fn release_after_reader<S>(
        &self,
        tracker: &ReaderTracker,
        work_index: Count,
        joined: &JoinedHandovers<S>,
    ) where
        S: Tables;
    /// Final cleanup releasing any unvisited work entries and orphan tables once shards finish.
    fn release_all<S>(&self, tracker: &ReaderTracker, joined: &JoinedHandovers<S>)
    where
        S: Tables;
}
