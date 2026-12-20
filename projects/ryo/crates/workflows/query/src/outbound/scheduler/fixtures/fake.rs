//! In-memory fake implementation of `SchedulerOutboundPort` for unit tests.

use super::super::errors::SchedulerError;
use super::super::interface::{
    OwnerRunServicePort, SchedulerOutboundPort, SpreadRunServicePort, WorkersRunServicePort,
};
use super::super::types::{JobCount, JobNumber, SchedulerFailure, Spread, WorkerCount};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};

/// Local zero-cost `Instruments` implementation for scheduler unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoopInstruments;

impl Instruments for NoopInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Genuine in-memory fake of [`SchedulerOutboundPort`] executing jobs deterministically inline.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SchedulerFake {
    /// Reported worker count.
    workers: WorkerCount,
}

impl SchedulerFake {
    /// Builds a healthy fake reporting `workers` workers.
    pub(crate) const fn with_workers(workers: WorkerCount) -> Self {
        Self { workers }
    }
}

/// Borrowed spread session for [`SchedulerFake`].
pub(crate) struct FakeSpreadWriter<'a, F> {
    /// Owning fake scheduler.
    fake: &'a SchedulerFake,
    /// Bound job closure.
    work: F,
}

impl<'a, F> From<(&'a SchedulerFake, F)> for FakeSpreadWriter<'a, F> {
    fn from((fake, work): (&'a SchedulerFake, F)) -> Self {
        Self { fake, work }
    }
}

impl<J, T, F> SpreadRunServicePort<J, T> for FakeSpreadWriter<'_, F>
where
    J: Send,
    T: Send,
    F: Fn(JobNumber, J) -> T + Sync,
{
    fn spread(
        self,
        jobs: super::super::types::ScheduledJobs<J>,
    ) -> Result<Spread<T>, SchedulerError> {
        if u32::from(self.fake.workers) == 0_u32 {
            return Err(SchedulerError::NoWorkers);
        }
        let mut values = Vec::with_capacity(jobs.len());
        for (index, job) in jobs.into_iter().enumerate() {
            let number = JobNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
            values.push((self.work)(number, job));
        }
        Ok(Spread { values })
    }
}

/// Borrowed owner-thread session for [`SchedulerFake`].
pub(crate) struct FakeOwnerWriter<'a, F> {
    /// Owning fake scheduler.
    fake: &'a SchedulerFake,
    /// Bound owner callback.
    work: F,
}

impl<'a, F> From<(&'a SchedulerFake, F)> for FakeOwnerWriter<'a, F> {
    fn from((fake, work): (&'a SchedulerFake, F)) -> Self {
        Self { fake, work }
    }
}

impl<T, F> OwnerRunServicePort<T> for FakeOwnerWriter<'_, F>
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    fn on_owner(self) -> Result<T, SchedulerError> {
        if u32::from(self.fake.workers) == 0_u32 {
            return Err(SchedulerError::NoWorkers);
        }
        Ok((self.work)())
    }
}

/// Borrowed per-worker session for [`SchedulerFake`].
pub(crate) struct FakeWorkersWriter<'a, F> {
    /// Owning fake scheduler.
    fake: &'a SchedulerFake,
    /// Bound worker callback.
    work: F,
}

impl<'a, F> From<(&'a SchedulerFake, F)> for FakeWorkersWriter<'a, F> {
    fn from((fake, work): (&'a SchedulerFake, F)) -> Self {
        Self { fake, work }
    }
}

impl<T, F> WorkersRunServicePort<T> for FakeWorkersWriter<'_, F>
where
    T: Send,
    F: Fn(JobNumber, JobCount) -> T + Sync,
{
    fn spread_workers(self, limit: JobCount) -> Result<Spread<T>, SchedulerError> {
        let workers = u32::from(self.fake.workers);
        if workers == 0_u32 {
            return Err(SchedulerError::NoWorkers);
        }
        let active = workers.min(u32::from(limit));
        let share = JobCount::from(active);
        let slots = vec![share; usize::try_from(active).unwrap_or(0_usize)];
        FakeSpreadWriter::from((self.fake, self.work))
            .spread(super::super::types::ScheduledJobs(slots))
    }
}

impl SchedulerOutboundPort for SchedulerFake {
    type SpreadSession<'a, J, T, F>
        = FakeSpreadWriter<'a, F>
    where
        Self: 'a,
        J: Send + 'a,
        T: Send + 'a,
        F: Fn(JobNumber, J) -> T + Sync + 'a;

    type OwnerSession<'a, T, F>
        = FakeOwnerWriter<'a, F>
    where
        Self: 'a,
        T: Send + 'a,
        F: FnOnce() -> T + Send + 'a;

    type WorkersSession<'a, T, F>
        = FakeWorkersWriter<'a, F>
    where
        Self: 'a,
        T: Send + 'a,
        F: Fn(JobNumber, JobCount) -> T + Sync + 'a;

    fn slots(&self) -> JobCount {
        JobCount::from(u32::from(self.workers))
    }
}

/// Failing fake of [`SchedulerOutboundPort`] that refuses every operation with a scripted error.
#[derive(Clone, Debug)]
pub(crate) struct FailingSchedulerFake {
    /// Error returned by `spread`, `on_owner`, and `spread_workers`.
    error: SchedulerError,
}

impl FailingSchedulerFake {
    /// Builds a failing fake returning `Unavailable` with the canonical fake message.
    pub(crate) fn unavailable() -> Self {
        Self {
            error: SchedulerError::Unavailable {
                reason: SchedulerFailure::from(String::from("the fake was told to fail")),
            },
        }
    }
}

/// Borrowed failing session for [`FailingSchedulerFake`].
pub(crate) struct FailingSchedulerWriter<'a, F> {
    /// Owning failing fake scheduler.
    fake: &'a FailingSchedulerFake,
    /// Bound closure dropped when the scripted failure is returned.
    work: F,
}

impl<'a, F> From<(&'a FailingSchedulerFake, F)> for FailingSchedulerWriter<'a, F> {
    fn from((fake, work): (&'a FailingSchedulerFake, F)) -> Self {
        Self { fake, work }
    }
}

impl<J, T, F> SpreadRunServicePort<J, T> for FailingSchedulerWriter<'_, F>
where
    J: Send,
    T: Send,
    F: Fn(JobNumber, J) -> T + Sync,
{
    fn spread(
        self,
        _jobs: super::super::types::ScheduledJobs<J>,
    ) -> Result<Spread<T>, SchedulerError> {
        drop(self.work);
        Err(self.fake.error.clone())
    }
}

impl<T, F> OwnerRunServicePort<T> for FailingSchedulerWriter<'_, F>
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    fn on_owner(self) -> Result<T, SchedulerError> {
        drop(self.work);
        Err(self.fake.error.clone())
    }
}

impl<T, F> WorkersRunServicePort<T> for FailingSchedulerWriter<'_, F>
where
    T: Send,
    F: Fn(JobNumber, JobCount) -> T + Sync,
{
    fn spread_workers(self, _limit: JobCount) -> Result<Spread<T>, SchedulerError> {
        drop(self.work);
        Err(self.fake.error.clone())
    }
}

impl SchedulerOutboundPort for FailingSchedulerFake {
    type SpreadSession<'a, J, T, F>
        = FailingSchedulerWriter<'a, F>
    where
        Self: 'a,
        J: Send + 'a,
        T: Send + 'a,
        F: Fn(JobNumber, J) -> T + Sync + 'a;

    type OwnerSession<'a, T, F>
        = FailingSchedulerWriter<'a, F>
    where
        Self: 'a,
        T: Send + 'a,
        F: FnOnce() -> T + Send + 'a;

    type WorkersSession<'a, T, F>
        = FailingSchedulerWriter<'a, F>
    where
        Self: 'a,
        T: Send + 'a,
        F: Fn(JobNumber, JobCount) -> T + Sync + 'a;

    fn slots(&self) -> JobCount {
        JobCount::from(0_u32)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
