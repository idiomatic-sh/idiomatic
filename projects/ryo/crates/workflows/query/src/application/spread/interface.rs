//! Dispatch a bounded batch of engine jobs through the query scheduler.

use ryo_engine::{
    CrossFileError, CrossFileJobs, CrossFileSpread, JobAnswers, ShardCount, ShardOrdinal,
};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The engine owns the spread entry. The query workflow dispatches the selected shard count.
pub(crate) trait SpreadServicePort<T: Tables>: CrossFileSpread<T> {
    /// Run the nonempty batch and merge worker answers in ordinal order.
    ///
    /// # Errors
    ///
    /// Report a failed dispatch or the first failed shard in ordinal order.
    fn dispatch<R>(
        &self,
        jobs: &CrossFileJobs<R>,
        width: ShardCount,
    ) -> Result<JobAnswers<T>, CrossFileError>
    where
        R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<T>, CrossFileError> + Sync;
}
