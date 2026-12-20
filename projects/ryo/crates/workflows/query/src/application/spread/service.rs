//! Concrete [`ShardSpreadServicePort`] backed by [`SchedulerOutboundPort`] and a measurement kit.

use super::constants::MAX_CROSS_FILE_SHARDS;
use super::interface::{SpreadDispatchServicePort, SpreadServicePort};
use super::types::{ShardCap, SpreadCount, SpreadOutcome, SpreadPoint};
use crate::outbound::scheduler::interface::{SchedulerOutboundPort, SpreadRunServicePort as _};
use crate::outbound::scheduler::types::{ScheduledJobs, SelectedScheduler};
use core::ops::Deref;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_engine::cross_file::errors::CrossFileError;
use ryo_engine::cross_file::types::{ShardCount, ShardOrdinal};
use ryo_engine::shard_spread::interface::{DispatchServicePort, ShardSpreadServicePort};
use ryo_engine::shard_spread::types::{CrossFileJobs, JobAnswers};
use ryo_table::table::types::TableOrdinal;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Dispatches cross-file rule shards across an injected [`SchedulerOutboundPort`] and merges shard answers
/// in deterministic shard order.
#[derive(Debug)]
pub(super) struct SpreadService<S, R, I> {
    /// Injected worker scheduler selection.
    scheduler: SelectedScheduler<S, R>,
    /// Optional closed-project cross-file shard cap.
    cap: ShardCap,
    /// Injected measurement kit.
    instruments: I,
}

impl<S, R, I> SpreadService<S, R, I>
where
    S: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    R: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    I: Instruments,
{
    /// Creates a cross-file spread adapter over `scheduler`, `cap`, and `instruments`.
    #[must_use = "pass the constructed SpreadService into a CrossFileService composition"]
    pub(super) const fn new(
        scheduler: SelectedScheduler<S, R>,
        cap: ShardCap,
        instruments: I,
    ) -> Self {
        Self {
            scheduler,
            cap,
            instruments,
        }
    }

    /// Resolves the maximum allowed cross-file shard count honoring `self.cap`.
    fn max_shards(&self) -> ShardCount {
        let cap = match self.cap {
            ShardCap::Unlimited => MAX_CROSS_FILE_SHARDS,
            ShardCap::Max(limit) => usize::try_from(u32::from(limit))
                .unwrap_or(MAX_CROSS_FILE_SHARDS)
                .clamp(1_usize, MAX_CROSS_FILE_SHARDS),
        };
        ShardCount::from(TableOrdinal::from_index(cap).0)
    }
}

/// Borrowed per-invocation spread handle binding a [`SpreadService`] owner to a shard runner.
pub(super) struct SpreadWriter<'a, Service, F> {
    /// Owning spread service.
    service: &'a Service,
    /// Interleaved shard runner closure.
    run: F,
}

impl<'a, Service, F> From<(&'a Service, F)> for SpreadWriter<'a, Service, F> {
    fn from((service, run): (&'a Service, F)) -> Self {
        Self { service, run }
    }
}

impl<S, R, T, I> ShardSpreadServicePort<T> for SpreadService<S, R, I>
where
    S: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    R: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    T: Tables,
    I: Instruments,
{
    type Session<'a, F>
        = SpreadWriter<'a, Self, F>
    where
        Self: 'a,
        F: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<T::Answers>, CrossFileError>
            + Sync
            + 'a;

    fn width(&self) -> ShardCount {
        <Self as SpreadServicePort<T>>::shard_width(self)
    }
}

impl<S, R, T, I> SpreadServicePort<T> for SpreadService<S, R, I>
where
    S: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    R: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    T: Tables,
    I: Instruments,
{
    type Dispatch<'a, F>
        = SpreadWriter<'a, Self, F>
    where
        Self: 'a,
        F: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<T::Answers>, CrossFileError>
            + Sync
            + 'a;

    fn shard_width(&self) -> ShardCount {
        let raw_slots = match &self.scheduler {
            SelectedScheduler::Sequential(sched) => u32::from(sched.slots()),
            SelectedScheduler::Rayon(sched) => u32::from(sched.slots()),
            SelectedScheduler::Unavailable(_) => 1_u32,
        };
        let max_shards =
            usize::try_from(u32::from(self.max_shards())).unwrap_or(MAX_CROSS_FILE_SHARDS);
        let slots = usize::try_from(raw_slots)
            .unwrap_or(MAX_CROSS_FILE_SHARDS)
            .clamp(1_usize, max_shards);
        ShardCount::from(TableOrdinal::from_index(slots).0)
    }
}

impl<S, R, T, I, F> DispatchServicePort<T> for SpreadWriter<'_, SpreadService<S, R, I>, F>
where
    S: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    R: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    T: Tables,
    I: Instruments,
    F: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<T::Answers>, CrossFileError> + Sync,
{
    fn spread(self, jobs: CrossFileJobs) -> Result<JobAnswers<T::Answers>, CrossFileError> {
        let point = PointName::from(SpreadPoint::CrossFile);
        let start = self.service.instruments.enter(point);

        let group_count = usize::from(jobs.group_count);
        if group_count == 0_usize {
            self.service
                .instruments
                .outcome(point, OutcomeName::from(SpreadOutcome::Empty));
            self.service.instruments.leave(start, &[]);
            return Ok(JobAnswers::default());
        }

        let max_shards =
            usize::try_from(u32::from(self.service.max_shards())).unwrap_or(MAX_CROSS_FILE_SHARDS);
        let shard_total = group_count.clamp(1_usize, max_shards);
        let shard_count = ShardCount::from(
            u32::try_from(shard_total).map_err(|_overflow| CrossFileError::WorkersFailed)?,
        );
        let counts = [MeasurementCount {
            name: CountName::from(SpreadCount::ShardsIn),
            value: CountAmount::from(u64::from(u32::from(shard_count))),
        }];
        let instruments = &self.service.instruments;
        let result = <Self as SpreadDispatchServicePort<T>>::dispatch(self, shard_count);
        let outcome = if result.is_ok() {
            SpreadOutcome::Completed
        } else {
            SpreadOutcome::Failed
        };
        instruments.outcome(point, OutcomeName::from(outcome));
        instruments.leave(start, &counts);
        result
    }
}

impl<S, R, T, I, F> SpreadDispatchServicePort<T> for SpreadWriter<'_, SpreadService<S, R, I>, F>
where
    S: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    R: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    T: Tables,
    I: Instruments,
    F: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<T::Answers>, CrossFileError> + Sync,
{
    fn dispatch(self, width: ShardCount) -> Result<JobAnswers<T::Answers>, CrossFileError> {
        let ordinals = ScheduledJobs((0_u32..u32::from(width)).collect());
        let run = self.run;
        let shards = match &self.service.scheduler {
            SelectedScheduler::Sequential(sched) => {
                <S::Target as SchedulerOutboundPort>::SpreadSession::from((
                    &**sched,
                    move |_job_num, ordinal| run(ShardOrdinal::from(ordinal), width),
                ))
                .spread(ordinals)
            }
            SelectedScheduler::Rayon(sched) => {
                <R::Target as SchedulerOutboundPort>::SpreadSession::from((
                    &**sched,
                    move |_job_num, ordinal| run(ShardOrdinal::from(ordinal), width),
                ))
                .spread(ordinals)
            }
            SelectedScheduler::Unavailable(_) => return Err(CrossFileError::WorkersFailed),
        }
        .map_err(|_err| CrossFileError::WorkersFailed)?;

        let mut merged = JobAnswers::default();
        for answer in shards.values {
            merged += answer?;
        }
        Ok(merged)
    }
}
