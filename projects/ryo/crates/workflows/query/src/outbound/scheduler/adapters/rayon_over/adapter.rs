//! Rayon thread-pool implementation of [`SchedulerOutboundPort`].

use super::connection::OwnedPoolConnection;
use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::interface::{
    OwnerRunServicePort, SchedulerOutboundPort, SpreadRunServicePort, WorkersRunServicePort,
};
use crate::outbound::scheduler::types::ScheduledJobs;
use crate::outbound::scheduler::types::{
    IndexedOutcome, JobCount, JobNumber, SchedulerCount, SchedulerOutcome, SchedulerPoint, Spread,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rayon::ThreadPool;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

/// Arming state for [`AbortOnUnwind`] so normal completion disarms explicitly without relying on
/// `std::thread::panicking()` (which can be true if `spread` is invoked during an outer `Drop`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AbortGuardState {
    /// Job is still executing; dropping in this state means the job unwound and must abort siblings.
    Armed,
    /// Job returned normally; drop is a no-op.
    Disarmed,
}

/// RAII guard that sets a shared abort flag if a worker job unwinds before disarming, stopping
/// sibling workers from pulling additional jobs from the queue.
struct AbortOnUnwind<'a> {
    /// Shared abort flag observed by sibling workers.
    aborted: &'a AtomicBool,
    /// Whether normal completion has disarmed this guard.
    state: AbortGuardState,
}

impl<'a> AbortOnUnwind<'a> {
    /// Arms a new unwind guard targeting `aborted`.
    const fn arm(aborted: &'a AtomicBool) -> Self {
        Self {
            aborted,
            state: AbortGuardState::Armed,
        }
    }

    /// Marks the guarded job completed normally so dropping this guard will not set `aborted`.
    const fn disarm(&mut self) {
        self.state = AbortGuardState::Disarmed;
    }
}

impl Drop for AbortOnUnwind<'_> {
    fn drop(&mut self) {
        if self.state == AbortGuardState::Armed {
            self.aborted.store(true, Ordering::Release);
        }
    }
}

/// Flattens worker buckets back into deterministic job-index order without inheriting outer closure generics.
fn collect_indexed_outcomes<T>(buckets: Vec<Vec<IndexedOutcome<T>>>, total: JobCount) -> Vec<T> {
    let mut ordered: Vec<IndexedOutcome<T>> =
        Vec::with_capacity(usize::try_from(u32::from(total)).unwrap_or(0_usize));
    for mut bucket in buckets {
        ordered.append(&mut bucket);
    }
    ordered.sort_unstable_by_key(|entry| entry.job);
    let mut values = Vec::with_capacity(ordered.len());
    for entry in ordered {
        values.push(entry.value);
    }
    values
}

/// Scheduler adapter dispatching work over an owned Rayon [`OwnedPoolConnection`].
#[derive(Debug)]
pub(super) struct SchedulerRayonOverAdapter<I> {
    /// Owned Rayon pool connection.
    pool: OwnedPoolConnection,
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> SchedulerRayonOverAdapter<I> {
    /// Builds a scheduler over an owned Rayon pool connection and measuring kit.
    #[must_use = "use the constructed Rayon scheduler adapter as a SchedulerOutboundPort"]
    pub(super) const fn new(pool: OwnedPoolConnection, instruments: I) -> Self {
        Self { pool, instruments }
    }
}

/// Borrowed writer binding a [`SchedulerRayonOverAdapter`] to one numbered-job closure.
pub(super) struct RayonSpreadWriter<'a, I: Instruments, F> {
    /// Owning Rayon scheduler adapter.
    adapter: &'a SchedulerRayonOverAdapter<I>,
    /// Job closure executed once per input item.
    work: F,
    /// Active spread span token closed on drop.
    rayon_spread_start: Option<I::Start>,
    /// Counts emitted when closing the spread span.
    rayon_spread_counts: Option<[MeasurementCount; 2]>,
}

impl<'a, I: Instruments, F> From<(&'a SchedulerRayonOverAdapter<I>, F)>
    for RayonSpreadWriter<'a, I, F>
{
    fn from((adapter, work): (&'a SchedulerRayonOverAdapter<I>, F)) -> Self {
        Self {
            adapter,
            work,
            rayon_spread_start: None,
            rayon_spread_counts: None,
        }
    }
}

impl<I: Instruments, F> Drop for RayonSpreadWriter<'_, I, F> {
    fn drop(&mut self) {
        if let (Some(start), Some(counts)) = (
            self.rayon_spread_start.take(),
            self.rayon_spread_counts.take(),
        ) {
            self.adapter.instruments.leave(start, &counts);
        }
    }
}

impl<I: Instruments, F> RayonSpreadWriter<'_, I, F> {
    /// Runs `jobs` on `pool`, preserving deterministic job-index order and propagating panics.
    fn spread_on_pool<J, T>(
        &self,
        pool: &ThreadPool,
        jobs: Vec<J>,
        job_count: JobCount,
    ) -> Spread<T>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        let total = jobs.len();
        if total == 0_usize {
            return Spread { values: Vec::new() };
        }
        let active = pool.current_num_threads().max(1_usize).min(total);
        let caller_thread = thread::current().id();
        let queue = Mutex::new((0..u32::from(job_count)).zip(jobs));
        let aborted = AtomicBool::new(false);
        let mut buckets: Vec<Vec<IndexedOutcome<T>>> =
            std::iter::repeat_with(Vec::new).take(active).collect();
        let instruments = &self.adapter.instruments;
        let work_ref = &self.work;
        pool.scope(|scope| {
            for bucket in &mut buckets {
                let queue_ref = &queue;
                let aborted_ref = &aborted;
                scope.spawn(move |_| {
                    loop {
                        if aborted_ref.load(Ordering::Acquire) {
                            break;
                        }
                        let next = queue_ref
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .next();
                        let Some((index, job)) = next else {
                            break;
                        };
                        let number = JobNumber::from(index);
                        let _job_guard = instruments.span(SchedulerPoint::Job.into());
                        let _off_owner_guard = if thread::current().id() == caller_thread {
                            None
                        } else {
                            Some(instruments.span(SchedulerPoint::OffOwnerJob.into()))
                        };
                        let mut abort_guard = AbortOnUnwind::arm(aborted_ref);
                        let value = work_ref(number, job);
                        abort_guard.disarm();
                        bucket.push(IndexedOutcome { job: number, value });
                    }
                });
            }
        });

        let values = collect_indexed_outcomes(buckets, job_count);
        Spread { values }
    }
}

impl<I, J, T, F> SpreadRunServicePort<J, T> for RayonSpreadWriter<'_, I, F>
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
        let slot_count = self.adapter.slots();
        let counts = [
            MeasurementCount {
                name: SchedulerCount::JobsIn.into(),
                value: CountAmount::from(u64::from(u32::from(job_count))),
            },
            MeasurementCount {
                name: SchedulerCount::WorkersOut.into(),
                value: CountAmount::from(u64::from(u32::from(slot_count))),
            },
        ];
        self.rayon_spread_start = Some(
            self.adapter
                .instruments
                .enter(SchedulerPoint::Spread.into()),
        );
        self.rayon_spread_counts = Some(counts);
        let pool = match self.adapter.pool.pool() {
            Ok(pool) => pool,
            Err(error) => {
                self.adapter.instruments.outcome(
                    SchedulerPoint::Spread.into(),
                    SchedulerOutcome::Unavailable.into(),
                );
                return Err(error);
            }
        };
        let spread = self.spread_on_pool(pool, jobs.0, job_count);
        self.adapter
            .instruments
            .outcome(SchedulerPoint::Spread.into(), SchedulerOutcome::Ran.into());
        Ok(spread)
    }
}

/// Borrowed writer binding a [`SchedulerRayonOverAdapter`] to one owner-thread callback.
pub(super) struct RayonOwnerWriter<'a, I, F> {
    /// Owning Rayon scheduler adapter.
    adapter: &'a SchedulerRayonOverAdapter<I>,
    /// Callback executed on worker zero.
    work: F,
}

impl<'a, I, F> From<(&'a SchedulerRayonOverAdapter<I>, F)> for RayonOwnerWriter<'a, I, F> {
    fn from((adapter, work): (&'a SchedulerRayonOverAdapter<I>, F)) -> Self {
        Self { adapter, work }
    }
}

impl<I, F> RayonOwnerWriter<'_, I, F> {
    /// Runs `self.work` on worker zero of `pool`.
    fn run_on_pool_owner<T>(self, pool: &ThreadPool) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        if pool.current_thread_index() == Some(0_usize) {
            return Ok((self.work)());
        }
        if pool.current_num_threads() <= 1_usize {
            return Ok(pool.install(self.work));
        }
        let task = Mutex::new(Some(self.work));
        let output: Mutex<Option<T>> = Mutex::new(None);
        pool.scope(|scope| {
            scope.spawn_broadcast(|_scope, worker| {
                if worker.index() == 0_usize
                    && let Some(callable) =
                        task.lock().unwrap_or_else(PoisonError::into_inner).take()
                {
                    let value = callable();
                    *output.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
                }
            });
        });
        output
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or(SchedulerError::NoWorkers)
    }
}

impl<I, T, F> OwnerRunServicePort<T> for RayonOwnerWriter<'_, I, F>
where
    I: Instruments,
    T: Send,
    F: FnOnce() -> T + Send,
{
    fn on_owner(self) -> Result<T, SchedulerError> {
        let adapter = self.adapter;
        let _guard = adapter.instruments.span(SchedulerPoint::OnOwner.into());
        let result = match adapter.pool.pool() {
            Ok(pool) => self.run_on_pool_owner(pool),
            Err(error) => Err(error),
        };
        let outcome = match &result {
            Ok(_) => SchedulerOutcome::Ran,
            Err(SchedulerError::NoWorkers) => SchedulerOutcome::NoWorkers,
            Err(SchedulerError::Unavailable { .. }) => SchedulerOutcome::Unavailable,
        };
        adapter
            .instruments
            .outcome(SchedulerPoint::OnOwner.into(), outcome.into());
        result
    }
}

/// Borrowed writer binding a [`SchedulerRayonOverAdapter`] to one per-worker callback.
pub(super) struct RayonWorkersWriter<'a, I: Instruments, F> {
    /// Owning Rayon scheduler adapter.
    adapter: &'a SchedulerRayonOverAdapter<I>,
    /// Worker callback invoked once per active worker slot.
    work: F,
    /// Active workers-spread span token closed on drop.
    rayon_workers_start: Option<I::Start>,
    /// Counts emitted when closing the workers-spread span.
    rayon_workers_counts: Option<[MeasurementCount; 2]>,
}

impl<'a, I: Instruments, F> From<(&'a SchedulerRayonOverAdapter<I>, F)>
    for RayonWorkersWriter<'a, I, F>
{
    fn from((adapter, work): (&'a SchedulerRayonOverAdapter<I>, F)) -> Self {
        Self {
            adapter,
            work,
            rayon_workers_start: None,
            rayon_workers_counts: None,
        }
    }
}

impl<I: Instruments, F> Drop for RayonWorkersWriter<'_, I, F> {
    fn drop(&mut self) {
        if let (Some(start), Some(counts)) = (
            self.rayon_workers_start.take(),
            self.rayon_workers_counts.take(),
        ) {
            self.adapter.instruments.leave(start, &counts);
        }
    }
}

impl<I, T, F> WorkersRunServicePort<T> for RayonWorkersWriter<'_, I, F>
where
    I: Instruments,
    T: Send,
    F: Fn(JobNumber, JobCount) -> T + Sync,
{
    fn spread_workers(mut self, limit: JobCount) -> Result<Spread<T>, SchedulerError> {
        let slot_count = self.adapter.slots();
        let active = u32::from(slot_count).max(1_u32).min(u32::from(limit));
        let share = JobCount::from(active);
        let total = usize::try_from(active).unwrap_or(0_usize);
        let counts = [
            MeasurementCount {
                name: SchedulerCount::JobsIn.into(),
                value: CountAmount::from(u64::from(active)),
            },
            MeasurementCount {
                name: SchedulerCount::WorkersOut.into(),
                value: CountAmount::from(u64::from(u32::from(slot_count))),
            },
        ];
        self.rayon_workers_start = Some(
            self.adapter
                .instruments
                .enter(SchedulerPoint::Spread.into()),
        );
        self.rayon_workers_counts = Some(counts);
        let pool = match self.adapter.pool.pool() {
            Ok(pool) => pool,
            Err(error) => {
                self.adapter.instruments.outcome(
                    SchedulerPoint::Spread.into(),
                    SchedulerOutcome::Unavailable.into(),
                );
                return Err(error);
            }
        };
        if total == 0_usize {
            self.adapter
                .instruments
                .outcome(SchedulerPoint::Spread.into(), SchedulerOutcome::Ran.into());
            return Ok(Spread { values: Vec::new() });
        }
        let caller_thread = thread::current().id();
        let queue = Mutex::new(0..active);
        let aborted = AtomicBool::new(false);
        let mut buckets: Vec<Vec<IndexedOutcome<T>>> =
            std::iter::repeat_with(Vec::new).take(total).collect();
        let instruments = &self.adapter.instruments;
        let work_ref = &self.work;
        pool.scope(|scope| {
            for bucket in &mut buckets {
                let queue_ref = &queue;
                let aborted_ref = &aborted;
                scope.spawn(move |_| {
                    loop {
                        if aborted_ref.load(Ordering::Acquire) {
                            break;
                        }
                        let next = queue_ref
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .next();
                        let Some(index) = next else {
                            break;
                        };
                        let number = JobNumber::from(index);
                        let _job_guard = instruments.span(SchedulerPoint::Job.into());
                        let _off_owner_guard = if thread::current().id() == caller_thread {
                            None
                        } else {
                            Some(instruments.span(SchedulerPoint::OffOwnerJob.into()))
                        };
                        let mut abort_guard = AbortOnUnwind::arm(aborted_ref);
                        let value = work_ref(number, share);
                        abort_guard.disarm();
                        bucket.push(IndexedOutcome { job: number, value });
                    }
                });
            }
        });
        let values = collect_indexed_outcomes(buckets, share);
        self.adapter
            .instruments
            .outcome(SchedulerPoint::Spread.into(), SchedulerOutcome::Ran.into());
        Ok(Spread { values })
    }
}

impl<I: Instruments> SchedulerOutboundPort for SchedulerRayonOverAdapter<I> {
    type SpreadSession<'a, J, T, F>
        = RayonSpreadWriter<'a, I, F>
    where
        Self: 'a,
        J: Send + 'a,
        T: Send + 'a,
        F: Fn(JobNumber, J) -> T + Sync + 'a;

    type OwnerSession<'a, T, F>
        = RayonOwnerWriter<'a, I, F>
    where
        Self: 'a,
        T: Send + 'a,
        F: FnOnce() -> T + Send + 'a;

    type WorkersSession<'a, T, F>
        = RayonWorkersWriter<'a, I, F>
    where
        Self: 'a,
        T: Send + 'a,
        F: Fn(JobNumber, JobCount) -> T + Sync + 'a;

    fn slots(&self) -> JobCount {
        self.pool.pool().map_or_else(
            |_| JobCount::from(0_u32),
            |pool| {
                JobCount::from(
                    ryo_table::table::types::Count::from(pool.current_num_threads()).ordinal(),
                )
            },
        )
    }
}
