//! Serial dispatch of bound cross-file jobs.
use super::interface::{DispatchServicePort, SpreadServicePort};
use super::types::{CrossFileJobs, JobAnswers};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{CrossFileAnswer, CrossFilePoint, ShardCount, ShardOrdinal};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::ops::AddAssign;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

impl<S: Tables> Debug for JobAnswers<S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(JobAnswers))
            .field(stringify!(entries), &self.entries.len())
            .finish()
    }
}
impl<S: Tables> Default for JobAnswers<S> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}
impl<S: Tables> AddAssign for JobAnswers<S> {
    fn add_assign(&mut self, mut other: Self) {
        self.entries.append(&mut other.entries);
    }
}
impl<S: Tables> From<JobAnswers<S>> for Vec<CrossFileAnswer<S>> {
    fn from(mut answers: JobAnswers<S>) -> Self {
        answers.entries.sort_by_key(|entry| entry.order);
        answers
            .entries
            .into_iter()
            .map(|entry| entry.answer)
            .collect()
    }
}

/// Runs all program groups on one shard.
#[derive(Clone, Debug)]
pub(super) struct SpreadService<I, R = ()> {
    /// Caller-selected recorder.
    instruments: I,
    /// Interleaved worker for a bound invocation.
    run: R,
}
impl<I: Instruments> SpreadService<I> {
    /// Bind the recorder before accepting any work.
    pub(super) const fn new(kit: I) -> Self {
        Self {
            instruments: kit,
            run: (),
        }
    }
}

impl<S: Tables, I: Instruments> SpreadServicePort<S> for SpreadService<I> {
    type Session<'a, R>
        = SpreadService<&'a Self, R>
    where
        Self: 'a,
        R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<S>, CrossFileError> + Sync + 'a;
    fn width(&self) -> ShardCount {
        ShardCount::from(1_u32)
    }
}
impl<P, R> From<(P, R)> for SpreadService<P, R> {
    fn from((instruments, run): (P, R)) -> Self {
        Self { instruments, run }
    }
}
impl<S, I, R> DispatchServicePort<S> for SpreadService<&SpreadService<I>, R>
where
    S: Tables,
    I: Instruments,
    R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<S>, CrossFileError> + Sync,
{
    fn spread(self, jobs: CrossFileJobs) -> Result<JobAnswers<S>, CrossFileError> {
        let width = SpreadServicePort::<S>::width(self.instruments);
        let spread_start = self
            .instruments
            .instruments
            .enter(CrossFilePoint::Spread.into());
        let job_start = self
            .instruments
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
        self.instruments.instruments.leave(job_start, &counts);
        self.instruments.instruments.leave(spread_start, &counts);
        result
    }
}
