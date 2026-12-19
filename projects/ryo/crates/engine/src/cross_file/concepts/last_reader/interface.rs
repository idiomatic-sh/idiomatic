//! The `last_reader` contract.

use super::types::{ReaderItem, ReaderTracker, RetainedSlot};
use crate::cross_file::concepts::joined::types::{BlockKey, FrontierSlotKey, JoinedHandovers};
use crate::cross_file::types::OwnedCutFrontier;
use rustc_hash::FxHashMap;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Operations available to the cross-file coordinator.
pub trait LastReaderServicePort: Send + Sync {
    /// Thread-safe retention session owning live carried blocks and frontiers until their last reader finishes.
    type Retention<'a, S>: From<(
            &'a Self,
            ReaderTracker,
            FxHashMap<BlockKey, Arc<S::Packed>>,
            FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>,
        )> + HandoverRetentionServicePort<S>
        + 'a
    where
        Self: 'a,
        S: Tables + 'a;
    /// Counts readers per frontier slot and per carried block across all work items of the call.
    fn count_readers<S>(
        &self,
        items: &[ReaderItem<'_>],
        joined: &JoinedHandovers<S>,
    ) -> ReaderTracker
    where
        S: Tables;
}

/// Concurrent access and last-reader release over retained carried blocks and cut frontiers.
pub trait HandoverRetentionServicePort<S: Tables>: Send + Sync {
    /// Returns a cloned handle to the retained cut frontier for `key`, if still live.
    fn frontier(&self, key: FrontierSlotKey) -> RetainedSlot<OwnedCutFrontier>;
    /// Returns a cloned handle to the retained packed block for `key`, if still live.
    fn block(&self, key: BlockKey) -> RetainedSlot<S::Packed>;
    /// Atomically decrements reader counts for `work_index` and immediately releases every frontier
    /// and carried block whose count reaches zero. Safe to invoke concurrently across shards.
    fn release_after_reader(&self, work_index: Count);
    /// Final cleanup releasing any unvisited work entries and orphan tables once shards finish.
    fn release_all(&self);
}
