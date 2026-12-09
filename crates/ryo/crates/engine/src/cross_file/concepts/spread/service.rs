//! Default single-shard serial `CrossFileSpread` implementation and `CrossFileJobs`/`JobAnswers`
//! operations.

use super::interface::CrossFileSpread;
use super::types::{
    CrossFileJobs, CrossFileJobsState, JobAnswers, JobAnswersState, ShardRunner, TaggedAnswer,
};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{
    CrossFileAnswer, CrossFileCount, CrossFilePoint, ShardCount, ShardOrdinal,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_table::{Count, Tables};

impl<'r, S> CrossFileJobs<'r, S>
where
    S: Tables,
{
    /// Constructs an opaque job batch inside the crate.
    #[must_use = "Pass CrossFileJobs to CrossFileSpread::spread."]
    pub(crate) fn new(
        group_count: Count,
        registered_work: Count,
        runner: &'r ShardRunner<'r, S>,
    ) -> Self {
        Self::from(CrossFileJobsState {
            group_count,
            registered_work,
            runner,
        })
    }

    /// Counts nonempty program groups so a spread driver bounds its shard count.
    #[must_use = "Use group_count to bound the number of interleaved shards."]
    pub fn group_count(&self) -> Count {
        self.as_ref().group_count
    }

    /// Returns total registered work including non-closed work for the parallel threshold check.
    #[must_use = "Compare registered_work against the parallel spread threshold."]
    pub fn registered_work(&self) -> Count {
        self.as_ref().registered_work
    }

    /// Executes program groups at interleaved `(ordinal, width)` and returns their tagged answers.
    ///
    /// # Errors
    ///
    /// Propagates [`CrossFileError`] if any rule budget read or shard evaluation fails.
    pub fn run_shard(
        &self,
        ordinal: ShardOrdinal,
        width: ShardCount,
    ) -> Result<JobAnswers<S>, CrossFileError> {
        (self.as_ref().runner)(ordinal, width)
    }
}

impl<S> JobAnswers<S>
where
    S: Tables,
{
    /// Starts an empty result accumulator before the first shard.
    #[must_use = "Append shard answers into this JobAnswers accumulator."]
    pub fn new() -> Self {
        Self::from(JobAnswersState {
            entries: Vec::new(),
        })
    }

    /// Appends another shard's tagged answers so the coordinator can restore original request order.
    pub fn append(&mut self, mut shard: Self) {
        self.as_mut().entries.append(&mut shard.as_mut().entries);
    }

    /// Records one tagged answer inside the crate.
    pub(crate) fn push_tagged(&mut self, order: Count, answer: CrossFileAnswer<S>) {
        self.as_mut().entries.push(TaggedAnswer { order, answer });
    }

    /// Returns the number of accumulated rule answers.
    pub(crate) fn len(&self) -> Count {
        Count::from(self.as_ref().entries.len())
    }

    /// Restores original coordinator order and yields the accumulated rule answers.
    pub(crate) fn into_ordered(self) -> Vec<CrossFileAnswer<S>> {
        let mut state: JobAnswersState<S> = self.into();
        state.entries.sort_by_key(|entry| entry.order);
        state
            .entries
            .into_iter()
            .map(|entry| entry.answer)
            .collect()
    }
}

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
        let spread_start = self.instruments.enter(CrossFilePoint::Spread.into());
        let job_start = self.instruments.enter(CrossFilePoint::SpreadJob.into());
        let result = jobs.run_shard(ShardOrdinal::from(0_u32), ShardCount::from(1_u32));
        let answer_count = match &result {
            Ok(answers) => u64::try_from(usize::from(answers.len())).unwrap_or(u64::MAX),
            Err(_) => 0_u64,
        };
        let counts = [MeasurementCount {
            name: CrossFileCount::RowsOut.into(),
            value: CountAmount::from(answer_count),
        }];
        self.instruments.leave(job_start, &counts);
        self.instruments.leave(spread_start, &counts);
        result
    }
}
