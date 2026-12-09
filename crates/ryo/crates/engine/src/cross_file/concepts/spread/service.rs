//! Default single-shard serial `CrossFileSpread` implementation.

use super::interface::CrossFileSpread;
use super::types::{CrossFileJobs, JobAnswers};
use crate::cross_file::constants::{CROSS_FILE_SPREAD, CROSS_FILE_SPREAD_JOB, ROWS_OUT};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{ShardCount, ShardOrdinal};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_table::Tables;

/// Serial spread policy that executes all program groups on one shard (`ordinal = 0`, `width = 1`).
#[derive(Clone, Debug)]
pub struct SerialSpread<I> {
    /// Measuring adapter recording `cross_file.spread` and `cross_file.spread.job`.
    instruments: I,
}

impl<I> SerialSpread<I>
where
    I: Instruments,
{
    /// Builds a serial spread service instrumented with `kit`.
    #[must_use = "Pass SerialSpread into CrossFileService::new for single-threaded execution."]
    pub const fn new(kit: I) -> Self {
        Self { instruments: kit }
    }
}

impl<S, I> CrossFileSpread<S> for SerialSpread<I>
where
    S: Tables,
    I: Instruments,
{
    fn spread(&self, jobs: CrossFileJobs<'_, S>) -> Result<JobAnswers<S>, CrossFileError> {
        let spread_start = self.instruments.enter(CROSS_FILE_SPREAD);
        let job_start = self.instruments.enter(CROSS_FILE_SPREAD_JOB);
        let result = jobs.run_shard(ShardOrdinal::from(0_u32), ShardCount::from(1_u32));
        let answer_count = match &result {
            Ok(answers) => u64::try_from(usize::from(answers.len())).unwrap_or(u64::MAX),
            Err(_) => 0_u64,
        };
        let counts = [MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(answer_count),
        }];
        self.instruments.leave(job_start, &counts);
        self.instruments.leave(spread_start, &counts);
        result
    }
}
