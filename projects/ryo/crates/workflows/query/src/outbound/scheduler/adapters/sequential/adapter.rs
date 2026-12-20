//! Single-threaded inline implementation of [`SchedulerOutboundPort`].

use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::interface::{
    OwnerRunServicePort, SchedulerOutboundPort, SpreadRunServicePort, WorkersRunServicePort,
};
use crate::outbound::scheduler::types::ScheduledJobs;
use crate::outbound::scheduler::types::{
    JobCount, JobNumber, SchedulerCount, SchedulerOutcome, SchedulerPoint, Spread,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};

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

/// Borrowed writer binding [`SchedulerSequentialAdapter`] to one numbered-job closure.
pub(super) struct SequentialSpreadWriter<'a, I: Instruments, F> {
    /// Owning sequential scheduler adapter.
    adapter: &'a SchedulerSequentialAdapter<I>,
    /// Job closure executed inline for each item.
    work: F,
    /// Active spread span token closed on drop.
    seq_spread_start: Option<I::Start>,
    /// Counts emitted when closing the spread span.
    seq_spread_counts: Option<[MeasurementCount; 2]>,
}

impl<'a, I: Instruments, F> From<(&'a SchedulerSequentialAdapter<I>, F)>
    for SequentialSpreadWriter<'a, I, F>
{
    fn from((adapter, work): (&'a SchedulerSequentialAdapter<I>, F)) -> Self {
        Self {
            adapter,
            work,
            seq_spread_start: None,
            seq_spread_counts: None,
        }
    }
}

impl<I: Instruments, F> Drop for SequentialSpreadWriter<'_, I, F> {
    fn drop(&mut self) {
        if let (Some(start), Some(counts)) =
            (self.seq_spread_start.take(), self.seq_spread_counts.take())
        {
            self.adapter.instruments.leave(start, &counts);
        }
    }
}

impl<I, J, T, F> SpreadRunServicePort<J, T> for SequentialSpreadWriter<'_, I, F>
where
    I: Instruments,
    J: Send,
    T: Send,
    F: Fn(JobNumber, J) -> T + Sync,
{
    fn spread(mut self, jobs: ScheduledJobs<J>) -> Result<Spread<T>, SchedulerError> {
        let job_count = JobCount::from(u32::try_from(jobs.len()).map_err(|error| {
            SchedulerError::Unavailable {
                reason: error.to_string().into(),
            }
        })?);
        let counts = [
            MeasurementCount {
                name: SchedulerCount::JobsIn.into(),
                value: CountAmount::from(u64::from(u32::from(job_count))),
            },
            MeasurementCount {
                name: SchedulerCount::WorkersOut.into(),
                value: CountAmount::from(1_u64),
            },
        ];
        self.seq_spread_start = Some(
            self.adapter
                .instruments
                .enter(SchedulerPoint::Spread.into()),
        );
        self.seq_spread_counts = Some(counts);
        let mut values = Vec::with_capacity(jobs.len());
        for (index, job) in (0..u32::from(job_count)).zip(jobs) {
            let number = JobNumber::from(index);
            let _job_guard = self.adapter.instruments.span(SchedulerPoint::Job.into());
            values.push((self.work)(number, job));
        }
        self.adapter
            .instruments
            .outcome(SchedulerPoint::Spread.into(), SchedulerOutcome::Ran.into());
        Ok(Spread { values })
    }
}

/// Borrowed writer binding [`SchedulerSequentialAdapter`] to one owner-thread callback.
pub(super) struct SequentialOwnerWriter<'a, I, F> {
    /// Owning sequential scheduler adapter.
    adapter: &'a SchedulerSequentialAdapter<I>,
    /// Callback executed inline.
    work: F,
}

impl<'a, I, F> From<(&'a SchedulerSequentialAdapter<I>, F)> for SequentialOwnerWriter<'a, I, F> {
    fn from((adapter, work): (&'a SchedulerSequentialAdapter<I>, F)) -> Self {
        Self { adapter, work }
    }
}

impl<I, T, F> OwnerRunServicePort<T> for SequentialOwnerWriter<'_, I, F>
where
    I: Instruments,
    T: Send,
    F: FnOnce() -> T + Send,
{
    fn on_owner(self) -> Result<T, SchedulerError> {
        let _guard = self
            .adapter
            .instruments
            .span(SchedulerPoint::OnOwner.into());
        let value = (self.work)();
        self.adapter
            .instruments
            .outcome(SchedulerPoint::OnOwner.into(), SchedulerOutcome::Ran.into());
        Ok(value)
    }
}

/// Borrowed writer binding [`SchedulerSequentialAdapter`] to one per-worker callback.
pub(super) struct SequentialWorkersWriter<'a, I: Instruments, F> {
    /// Owning sequential scheduler adapter.
    adapter: &'a SchedulerSequentialAdapter<I>,
    /// Worker callback invoked inline up to one slot.
    work: F,
    /// Active workers-spread span token closed on drop.
    seq_workers_start: Option<I::Start>,
    /// Counts emitted when closing the workers-spread span.
    seq_workers_counts: Option<[MeasurementCount; 2]>,
}

impl<'a, I: Instruments, F> From<(&'a SchedulerSequentialAdapter<I>, F)>
    for SequentialWorkersWriter<'a, I, F>
{
    fn from((adapter, work): (&'a SchedulerSequentialAdapter<I>, F)) -> Self {
        Self {
            adapter,
            work,
            seq_workers_start: None,
            seq_workers_counts: None,
        }
    }
}

impl<I: Instruments, F> Drop for SequentialWorkersWriter<'_, I, F> {
    fn drop(&mut self) {
        if let (Some(start), Some(counts)) = (
            self.seq_workers_start.take(),
            self.seq_workers_counts.take(),
        ) {
            self.adapter.instruments.leave(start, &counts);
        }
    }
}

impl<I, T, F> WorkersRunServicePort<T> for SequentialWorkersWriter<'_, I, F>
where
    I: Instruments,
    T: Send,
    F: Fn(JobNumber, JobCount) -> T + Sync,
{
    fn spread_workers(mut self, limit: JobCount) -> Result<Spread<T>, SchedulerError> {
        let active = u32::from(limit).min(1_u32);
        let share = JobCount::from(active);
        let total = usize::try_from(active).unwrap_or(0_usize);
        let counts = [
            MeasurementCount {
                name: SchedulerCount::JobsIn.into(),
                value: CountAmount::from(u64::from(active)),
            },
            MeasurementCount {
                name: SchedulerCount::WorkersOut.into(),
                value: CountAmount::from(1_u64),
            },
        ];
        self.seq_workers_start = Some(
            self.adapter
                .instruments
                .enter(SchedulerPoint::Spread.into()),
        );
        self.seq_workers_counts = Some(counts);
        let mut values = Vec::with_capacity(total);
        for index in 0..active {
            let number = JobNumber::from(index);
            let _job_guard = self.adapter.instruments.span(SchedulerPoint::Job.into());
            values.push((self.work)(number, share));
        }
        self.adapter
            .instruments
            .outcome(SchedulerPoint::Spread.into(), SchedulerOutcome::Ran.into());
        Ok(Spread { values })
    }
}

impl<I: Instruments> SchedulerOutboundPort for SchedulerSequentialAdapter<I> {
    type SpreadSession<'a, J, T, F>
        = SequentialSpreadWriter<'a, I, F>
    where
        Self: 'a,
        J: Send + 'a,
        T: Send + 'a,
        F: Fn(JobNumber, J) -> T + Sync + 'a;

    type OwnerSession<'a, T, F>
        = SequentialOwnerWriter<'a, I, F>
    where
        Self: 'a,
        T: Send + 'a,
        F: FnOnce() -> T + Send + 'a;

    type WorkersSession<'a, T, F>
        = SequentialWorkersWriter<'a, I, F>
    where
        Self: 'a,
        T: Send + 'a,
        F: Fn(JobNumber, JobCount) -> T + Sync + 'a;

    fn slots(&self) -> JobCount {
        JobCount::from(1_u32)
    }
}
