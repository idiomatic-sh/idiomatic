//! Concrete [`ryo_engine::CrossFileSpread`] backed by [`SchedulerOutboundPort`] and a measurement kit.

use super::constants::MAX_CROSS_FILE_SHARDS;
use super::interface::SpreadServicePort;
use super::types::{SpreadCount, SpreadOutcome, SpreadPoint};
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_engine::{
    CrossFileError, CrossFileJobs, CrossFileSpread, JobAnswers, ShardCount, ShardOrdinal,
};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Dispatches cross-file rule shards across an injected [`SchedulerOutboundPort`] and merges shard answers
/// in deterministic shard order.
#[derive(Debug)]
pub(super) struct SpreadService<S, I> {
    /// Injected worker scheduler.
    scheduler: S,
    /// Injected measurement kit.
    instruments: I,
}

impl<S: SchedulerOutboundPort, I: Instruments> SpreadService<S, I> {
    /// Creates a cross-file spread adapter over `scheduler` and `instruments`.
    #[must_use = "pass the constructed SpreadService into a CrossFileService composition"]
    pub(super) const fn new(scheduler: S, instruments: I) -> Self {
        Self {
            scheduler,
            instruments,
        }
    }
}

impl<S, T, I> CrossFileSpread<T> for SpreadService<S, I>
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
        let counts = [MeasurementCount {
            name: CountName::from(SpreadCount::ShardsIn),
            value: CountAmount::from(u64::from(u32::from(shard_count))),
        }];
        let result = self.dispatch(&jobs, shard_count);
        let outcome = if result.is_ok() {
            SpreadOutcome::Completed
        } else {
            SpreadOutcome::Failed
        };
        self.instruments.outcome(point, OutcomeName::from(outcome));
        self.instruments.leave(start, &counts);
        result
    }
}

impl<S, T, I> SpreadServicePort<T> for SpreadService<S, I>
where
    S: SchedulerOutboundPort,
    T: Tables,
    I: Instruments,
{
    fn dispatch<R>(
        &self,
        jobs: &CrossFileJobs<R>,
        width: ShardCount,
    ) -> Result<JobAnswers<T>, CrossFileError>
    where
        R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<T>, CrossFileError> + Sync,
    {
        let ordinals = (0_u32..u32::from(width)).collect();
        let shards = self
            .scheduler
            .spread(ordinals, |_job_num, ordinal| {
                jobs.run_shard(ShardOrdinal::from(ordinal), width)
            })
            .map_err(|_err| CrossFileError::WorkersFailed)?;

        let mut merged = JobAnswers::new();
        for answer in shards.values {
            merged.append(answer?);
        }
        Ok(merged)
    }
}
