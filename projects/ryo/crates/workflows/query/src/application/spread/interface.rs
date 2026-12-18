//! Dispatch a bounded batch of engine jobs through the query scheduler.

use ryo_engine::cross_file::errors::CrossFileError;
use ryo_engine::cross_file::types::{ShardCount, ShardOrdinal};
use ryo_engine::shard_spread::interface::ShardSpreadServicePort;
use ryo_engine::shard_spread::types::JobAnswers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The engine owns the spread entry. The query workflow dispatches the selected shard count.
pub(crate) trait SpreadServicePort<T: Tables>: ShardSpreadServicePort<T> {
    /// Bound dispatch handle executing a single nonempty shard batch at a chosen width.
    type Dispatch<'a, R>: From<(&'a Self, R)> + SpreadDispatchServicePort<T>
    where
        Self: 'a,
        R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<T::Answers>, CrossFileError>
            + Sync
            + 'a;

    /// Clamped number of cross-file shards offered by the bound scheduler.
    fn shard_width(&self) -> ShardCount;
}

/// Borrowed dispatch for a single nonempty shard batch.
pub(crate) trait SpreadDispatchServicePort<T: Tables> {
    /// Run the nonempty batch across `width` shards and merge worker answers in ordinal order.
    ///
    /// # Errors
    ///
    /// Report a failed dispatch or the first failed shard in ordinal order.
    fn dispatch(self, width: ShardCount) -> Result<JobAnswers<T::Answers>, CrossFileError>;
}
