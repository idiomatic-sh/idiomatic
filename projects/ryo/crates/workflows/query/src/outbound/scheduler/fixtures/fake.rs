//! In-memory fake implementation of `SchedulerOutboundPort` for unit tests.

use super::super::errors::SchedulerError;
use super::super::interface::SchedulerOutboundPort;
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

impl SchedulerOutboundPort for SchedulerFake {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        if u32::from(self.workers) == 0_u32 {
            return Err(SchedulerError::NoWorkers);
        }
        let mut values = Vec::with_capacity(jobs.len());
        for (index, job) in jobs.into_iter().enumerate() {
            let number = JobNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
            values.push(work(number, job));
        }
        Ok(Spread { values })
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        if u32::from(self.workers) == 0_u32 {
            return Err(SchedulerError::NoWorkers);
        }
        Ok(work())
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        let workers = u32::from(self.workers);
        if workers == 0_u32 {
            return Err(SchedulerError::NoWorkers);
        }
        let active = workers.min(u32::from(limit));
        let share = JobCount::from(active);
        let slots = vec![share; usize::try_from(active).unwrap_or(0_usize)];
        self.spread(slots, work)
    }
}

/// Failing fake of [`SchedulerOutboundPort`] that refuses every operation with a scripted error.
#[derive(Clone, Debug)]
pub(crate) struct FailingSchedulerFake {
    /// Error returned by `spread` and `on_owner`.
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

impl SchedulerOutboundPort for FailingSchedulerFake {
    fn spread<J, T, F>(&self, _jobs: Vec<J>, _work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        Err(self.error.clone())
    }

    fn on_owner<T, F>(&self, _work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        Err(self.error.clone())
    }

    fn spread_workers<T, F>(&self, _limit: JobCount, _work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        Err(self.error.clone())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
