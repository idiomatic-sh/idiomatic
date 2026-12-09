//! In-memory fake implementation of `SchedulerPort` for unit tests.

use super::super::errors::SchedulerError;
use super::super::interface::SchedulerPort;
use super::super::types::{JobNumber, SchedulerFailure, Spread, WorkerCount};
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

/// Genuine in-memory fake of [`SchedulerPort`] executing jobs deterministically inline.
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

impl SchedulerPort for SchedulerFake {
    fn workers(&self) -> WorkerCount {
        self.workers
    }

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
}

/// Failing fake of [`SchedulerPort`] that refuses every operation with a scripted error.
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

impl SchedulerPort for FailingSchedulerFake {
    fn workers(&self) -> WorkerCount {
        WorkerCount::from(0_u32)
    }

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
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
