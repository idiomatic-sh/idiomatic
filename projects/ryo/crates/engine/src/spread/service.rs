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

/// Runs all program groups on one shard.
#[derive(Clone, Debug)]
pub(super) struct SpreadService<S> {
    /// Caller-selected recorder or bound invocation pair.
    state: S,
}
impl<I: Instruments> SpreadService<I> {
    /// Bind the recorder before accepting any work.
    pub(super) const fn new(kit: I) -> Self {
        Self { state: kit }
    }
}

impl<S: Tables, I: Instruments> SpreadServicePort<S> for SpreadService<I> {
    type Session<'a, R>
        = SpreadService<(&'a Self, R)>
    where
        Self: 'a,
        R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<S::Answers>, CrossFileError>
            + Sync
            + 'a;
    fn width(&self) -> ShardCount {
        ShardCount::from(1_u32)
    }
}
impl<P, R> From<(P, R)> for SpreadService<(P, R)> {
    fn from(state: (P, R)) -> Self {
        Self { state }
    }
}
impl<S, I, R> DispatchServicePort<S> for SpreadService<(&SpreadService<I>, R)>
where
    S: Tables,
    I: Instruments,
    R: Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<S::Answers>, CrossFileError> + Sync,
{
    fn spread(self, jobs: CrossFileJobs) -> Result<JobAnswers<S::Answers>, CrossFileError> {
        let (service, run) = self.state;
        let width = SpreadServicePort::<S>::width(service);
        let spread_start = service.state.enter(CrossFilePoint::Spread.into());
        let job_start = service.state.enter(CrossFilePoint::SpreadJob.into());
        let result = run(ShardOrdinal::from(0_u32), width);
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
        service.state.leave(job_start, &counts);
        service.state.leave(spread_start, &counts);
        result
    }
}
