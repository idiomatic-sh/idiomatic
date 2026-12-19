//! Contract for spreading cross-file evaluation jobs across one or more interleaved shards.

use super::types::{CrossFileJobs, JobAnswers};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{ShardCount, ShardOrdinal};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Runs a call's cross-file shard jobs either serially or across parallel workers.
pub trait ShardSpreadServicePort<S>: Send + Sync
where
    S: Tables,
{
    /// Bind this invocation's interleaved worker to the selected scheduler.
    type Session<'a, R>: From<(&'a Self, R)> + DispatchServicePort<S>
    where
        Self: 'a,
        R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<S::Answers>, CrossFileError>
            + Sync
            + 'a;
    /// Select the number of shards for this call.
    fn width(&self) -> ShardCount;
}

/// Borrowed dispatch for a single coordinator invocation.
pub trait DispatchServicePort<S: Tables> {
    /// Run the selected shards and return their accumulated tagged answers.
    ///
    /// # Errors
    ///
    /// Returns the worker failure or the rule's budget measurement error.
    fn spread(self, jobs: CrossFileJobs) -> Result<JobAnswers<S::Answers>, CrossFileError>;
}
