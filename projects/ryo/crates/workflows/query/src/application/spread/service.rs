//! Concrete [`ryo_engine::CrossFileSpread`] backed by [`SchedulerOutboundPort`] and a measurement kit.

use super::constants::MAX_CROSS_FILE_SHARDS;
use super::types::{SpreadCount, SpreadOutcome, SpreadPoint};
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_engine::{
    CrossFileError, CrossFileJobs, CrossFileSpread, JobAnswers, ShardCount, ShardOrdinal,
};
use ryo_table::Tables;

/// Dispatches cross-file rule shards across an injected [`SchedulerOutboundPort`] and merges shard answers
/// in deterministic shard order.
#[derive(Debug)]
pub struct SchedulerCrossFileSpread<S, I> {
    /// Injected worker scheduler.
    scheduler: S,
    /// Injected measurement kit.
    instruments: I,
}

impl<S, I> SchedulerCrossFileSpread<S, I> {
    /// Creates a cross-file spread adapter over `scheduler` and `instruments`.
    #[must_use = "pass the constructed SchedulerCrossFileSpread into a CrossFileService composition"]
    pub const fn new(scheduler: S, instruments: I) -> Self {
        Self {
            scheduler,
            instruments,
        }
    }
}

impl<S, T, I> CrossFileSpread<T> for SchedulerCrossFileSpread<S, I>
where
    S: SchedulerOutboundPort,
    T: Tables,
    I: Instruments,
{
    fn spread(
        &self,
        jobs: CrossFileJobs<
            impl Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<T>, CrossFileError> + Sync,
        >,
    ) -> Result<JobAnswers<T>, CrossFileError> {
        let point = PointName::from(SpreadPoint::CrossFile);
        let start = self.instruments.enter(point);

        let group_count = usize::from(jobs.group_count());
        if group_count == 0_usize {
            self.instruments
                .outcome(point, OutcomeName::from(SpreadOutcome::Empty));
            self.instruments.leave(start, &[]);
            return Ok(JobAnswers::new());
        }

        let shard_total = group_count.clamp(1_usize, MAX_CROSS_FILE_SHARDS);
        let shard_count = ShardCount::from(u32::try_from(shard_total).unwrap_or(u32::MAX));
        let ordinals: Vec<u32> = (0_usize..shard_total)
            .map(|idx| u32::try_from(idx).unwrap_or(u32::MAX))
            .collect();

        let counts = [MeasurementCount {
            name: CountName::from(SpreadCount::ShardsIn),
            value: CountAmount::from(u64::try_from(shard_total).unwrap_or(u64::MAX)),
        }];

        let spread_result = self
            .scheduler
            .spread(ordinals, |_job_num, shard_raw| {
                jobs.run_shard(ShardOrdinal::from(shard_raw), shard_count)
            })
            .map_err(|_err| CrossFileError::WorkersFailed);

        let shard_answers = match spread_result {
            Ok(spread) => spread.values,
            Err(err) => {
                self.instruments
                    .outcome(point, OutcomeName::from(SpreadOutcome::Failed));
                self.instruments.leave(start, &counts);
                return Err(err);
            }
        };

        let mut merged = JobAnswers::new();
        for answer in shard_answers {
            match answer {
                Ok(part) => merged.append(part),
                Err(err) => {
                    self.instruments
                        .outcome(point, OutcomeName::from(SpreadOutcome::Failed));
                    self.instruments.leave(start, &counts);
                    return Err(err);
                }
            }
        }

        self.instruments
            .outcome(point, OutcomeName::from(SpreadOutcome::Completed));
        self.instruments.leave(start, &counts);
        Ok(merged)
    }
}
