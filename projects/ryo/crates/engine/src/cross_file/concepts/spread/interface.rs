//! Contract for spreading cross-file evaluation jobs across one or more interleaved shards.

use super::types::{CrossFileJobs, JobAnswers};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{ShardCount, ShardOrdinal};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Runs a call's cross-file shard jobs either serially or across parallel workers.
pub trait CrossFileSpread<S>: Send + Sync
where
    S: Tables,
{
    /// Executes the call's cross-file jobs and returns tagged answers, or [`CrossFileError::WorkersFailed`]
    /// if a worker fails.
    ///
    /// # Errors
    ///
    /// Returns [`CrossFileError::WorkersFailed`] on worker failure or propagates [`CrossFileError::MemoryRead`].
    fn spread(
        &self,
        jobs: CrossFileJobs<
            impl Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<S>, CrossFileError> + Sync,
        >,
    ) -> Result<JobAnswers<S>, CrossFileError>;
}
