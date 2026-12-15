//! Single-threaded inline implementation of [`SchedulerOutboundPort`].

use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::{
    JobCount, JobNumber, SchedulerCount, SchedulerOutcome, SchedulerPoint, Spread, SpreadCounts,
    WorkerCount,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};

/// RAII span guard ensuring every entered instrumentation point leaves cleanly even on unwind.
struct SpanGuard<'a, I: Instruments> {
    /// Measuring kit.
    instruments: &'a I,
    /// Open span token consumed on drop.
    start: Option<I::Start>,
    /// Optional spread counts emitted on leave.
    counts: Option<SpreadCounts>,
}

impl<'a, I: Instruments> SpanGuard<'a, I> {
    /// Opens a span at `point`.
    fn enter(instruments: &'a I, point: SchedulerPoint) -> Self {
        Self {
            instruments,
            start: Some(instruments.enter(point.into())),
            counts: None,
        }
    }

    /// Opens a span at `point` with `(jobs_in, workers_out)` counts recorded on drop.
    fn enter_counted(
        instruments: &'a I,
        point: SchedulerPoint,
        jobs: JobCount,
        workers: WorkerCount,
    ) -> Self {
        Self {
            instruments,
            start: Some(instruments.enter(point.into())),
            counts: Some(SpreadCounts { jobs, workers }),
        }
    }
}

impl<I: Instruments> Drop for SpanGuard<'_, I> {
    fn drop(&mut self) {
        let Some(start) = self.start.take() else {
            return;
        };
        match self.counts {
            Some(SpreadCounts { jobs, workers }) => {
                self.instruments.leave(
                    start,
                    &[
                        MeasurementCount {
                            name: SchedulerCount::JobsIn.into(),
                            value: CountAmount::from(u64::from(u32::from(jobs))),
                        },
                        MeasurementCount {
                            name: SchedulerCount::WorkersOut.into(),
                            value: CountAmount::from(u64::from(u32::from(workers))),
                        },
                    ],
                );
            }
            None => self.instruments.leave(start, &[]),
        }
    }
}

/// Scheduler adapter executing every job inline on the calling thread in deterministic order.
#[derive(Debug)]
pub(super) struct SchedulerSequentialAdapter<I> {
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> SchedulerSequentialAdapter<I> {
    /// Builds a single-worker sequential scheduler with `instruments`.
    #[must_use = "use the constructed sequential scheduler adapter as a SchedulerOutboundPort"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SchedulerOutboundPort for SchedulerSequentialAdapter<I> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        let job_count = JobCount::from(u32::try_from(jobs.len()).unwrap_or(u32::MAX));
        let _guard = SpanGuard::enter_counted(
            &self.instruments,
            SchedulerPoint::Spread,
            job_count,
            WorkerCount::from(1_u32),
        );
        let mut values = Vec::with_capacity(jobs.len());
        for (index, job) in jobs.into_iter().enumerate() {
            let number = JobNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
            let _job_guard = SpanGuard::enter(&self.instruments, SchedulerPoint::Job);
            values.push(work(number, job));
        }
        self.instruments
            .outcome(SchedulerPoint::Spread.into(), SchedulerOutcome::Ran.into());
        Ok(Spread { values })
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        let _guard = SpanGuard::enter(&self.instruments, SchedulerPoint::OnOwner);
        let value = work();
        self.instruments
            .outcome(SchedulerPoint::OnOwner.into(), SchedulerOutcome::Ran.into());
        Ok(value)
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        let active = u32::from(limit).min(1_u32);
        let share = JobCount::from(active);
        let slots = vec![share; usize::try_from(active).unwrap_or(0_usize)];
        self.spread(slots, work)
    }
}
