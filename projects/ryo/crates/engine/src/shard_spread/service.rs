//! Serial dispatch of bound cross-file jobs.
use super::interface::{DispatchServicePort, ShardSpreadServicePort};
use super::types::{CrossFileJobs, JobAnswers};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{CrossFileAnswer, CrossFilePoint, ShardCount, ShardOrdinal};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::ops::AddAssign;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

impl<A> Debug for JobAnswers<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(JobAnswers))
            .field(stringify!(entries), &self.entries.len())
            .finish()
    }
}
impl<A> Default for JobAnswers<A> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}
impl<A> AddAssign for JobAnswers<A> {
    fn add_assign(&mut self, mut rhs: Self) {
        self.entries.append(&mut rhs.entries);
    }
}
impl<A> From<JobAnswers<A>> for Vec<CrossFileAnswer<A>> {
    fn from(mut answers: JobAnswers<A>) -> Self {
        answers.entries.sort_by_key(|entry| entry.order);
        answers
            .entries
            .into_iter()
            .map(|entry| entry.answer)
            .collect()
    }
}

/// Runs all program groups serially on one shard.
#[derive(Clone, Debug)]
pub(super) struct ShardSpreadService<I> {
    /// Measuring adapter recording `cross_file.spread` windows.
    instruments: I,
}

impl<I: Instruments> ShardSpreadService<I> {
    /// Bind the recorder before accepting any work.
    pub(super) const fn new(kit: I) -> Self {
        Self { instruments: kit }
    }
}

/// Borrowed serial dispatch writer binding a [`ShardSpreadService`] owner to a shard runner.
pub(super) struct SerialSpreadWriter<'a, P, R> {
    /// Owning spread policy.
    service: &'a P,
    /// Interleaved shard worker closure.
    run: R,
}

impl<'a, P, R> SerialSpreadWriter<'a, P, R> {
    /// Bind the owning spread policy and shard runner.
    pub(super) const fn with(service: &'a P, run: R) -> Self {
        Self { service, run }
    }
}

impl<'a, P, R> From<(&'a P, R)> for SerialSpreadWriter<'a, P, R> {
    fn from((service, run): (&'a P, R)) -> Self {
        Self::with(service, run)
    }
}

impl<S: Tables, I: Instruments> ShardSpreadServicePort<S> for ShardSpreadService<I> {
    type Session<'a, R>
        = SerialSpreadWriter<'a, Self, R>
    where
        Self: 'a,
        R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<S::Answers>, CrossFileError>
            + Sync
            + 'a;
    fn width(&self) -> ShardCount {
        ShardCount::from(1_u32)
    }
}

impl<S, I, R> DispatchServicePort<S> for SerialSpreadWriter<'_, ShardSpreadService<I>, R>
where
    S: Tables,
    I: Instruments,
    R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<S::Answers>, CrossFileError> + Sync,
{
    fn spread(self, jobs: CrossFileJobs) -> Result<JobAnswers<S::Answers>, CrossFileError> {
        let width = ShardSpreadServicePort::<S>::width(self.service);
        let spread_start = self
            .service
            .instruments
            .enter(CrossFilePoint::Spread.into());
        let job_start = self
            .service
            .instruments
            .enter(CrossFilePoint::SpreadJob.into());
        let result = (self.run)(ShardOrdinal::from(0_u32), width);
        let answer_count = match &result {
            Ok(answers) => u64::try_from(answers.entries.len()).unwrap_or(u64::MAX),
            Err(_) => 0_u64,
        };
        let counts = [
            MeasurementCount {
                name: CrossFileCount::RowsIn.into(),
                value: CountAmount::from(
                    u64::try_from(usize::from(jobs.registered_work)).unwrap_or(u64::MAX),
                ),
            },
            MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(answer_count),
            },
        ];
        self.service.instruments.leave(job_start, &counts);
        self.service.instruments.leave(spread_start, &counts);
        result
    }
}
