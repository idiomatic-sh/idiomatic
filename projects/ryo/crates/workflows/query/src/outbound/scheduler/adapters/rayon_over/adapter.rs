//! Caller-supplied Rayon thread-pool implementation of [`SchedulerOutboundPort`].

use super::connection::PoolConnection;
use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::{
    JobCount, JobNumber, SchedulerCount, SchedulerOutcome, SchedulerPoint, Spread, SpreadCounts,
    WorkerCount,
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

/// Scheduler adapter dispatching work over a caller-supplied [`PoolConnection`].
#[derive(Debug)]
pub(super) struct SchedulerRayonOverAdapter<P, I> {
    /// Caller-supplied pool reference.
    pool: P,
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<P, I> SchedulerRayonOverAdapter<P, I> {
    /// Builds a scheduler over a caller-supplied pool and measuring kit.
    #[must_use = "use the constructed shared-pool scheduler adapter as a SchedulerOutboundPort"]
    pub(super) const fn new(pool: P, instruments: I) -> Self {
        Self { pool, instruments }
    }
}

impl<P, I> SchedulerRayonOverAdapter<P, I>
where
    P: PoolConnection,
    I: Instruments,
{
    /// Reports the effective worker count for internal span counts.
    fn worker_count(&self) -> WorkerCount {
        self.pool.pool().map_or_else(
            |_| WorkerCount::from(0_u32),
            |pool| WorkerCount::from(u32::try_from(pool.current_num_threads()).unwrap_or(1_u32)),
        )
    }

    /// Runs `jobs` on `pool`, preserving deterministic job-index order and propagating panics.
    fn spread_on_pool<J, T, F>(&self, pool: &ThreadPool, jobs: Vec<J>, work: F) -> Spread<T>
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
        let queue = Mutex::new(jobs.into_iter().enumerate());
        let aborted = AtomicBool::new(false);
        let mut buckets: Vec<Vec<(usize, T)>> =
            std::iter::repeat_with(Vec::new).take(active).collect();
        let instruments = &self.instruments;
        pool.scope(|scope| {
            for bucket in &mut buckets {
                let queue_ref = &queue;
                let work_ref = &work;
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
                        let number = JobNumber::from(u32::try_from(index).unwrap_or(u32::MAX));
                        let _job_guard = SpanGuard::enter(instruments, SchedulerPoint::Job);
                        let _off_owner_guard = (thread::current().id() != caller_thread)
                            .then(|| SpanGuard::enter(instruments, SchedulerPoint::OffOwnerJob));
                        let mut abort_guard = AbortOnUnwind::arm(aborted_ref);
                        let value = work_ref(number, job);
                        abort_guard.disarm();
                        bucket.push((index, value));
                    }
                });
            }
        });

        let mut ordered: Vec<(usize, T)> = Vec::with_capacity(total);
        for mut bucket in buckets {
            ordered.append(&mut bucket);
        }
        ordered.sort_unstable_by_key(|(index, _)| *index);
        let values = ordered.into_iter().map(|(_, value)| value).collect();
        Spread { values }
    }
}

/// Runs `work` on worker zero of `pool`.
fn run_on_pool_owner<T, F>(pool: &ThreadPool, work: F) -> Result<T, SchedulerError>
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    if pool.current_thread_index() == Some(0_usize) {
        return Ok(work());
    }
    if pool.current_num_threads() <= 1_usize {
        return Ok(pool.install(work));
    }
    let task = Mutex::new(Some(work));
    let output: Mutex<Option<T>> = Mutex::new(None);
    drop(pool.broadcast(|worker| {
        if worker.index() == 0_usize
            && let Some(callable) = task.lock().unwrap_or_else(PoisonError::into_inner).take()
        {
            let value = callable();
            *output.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
        }
    }));
    output
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or(SchedulerError::NoWorkers)
}

impl<P, I> SchedulerOutboundPort for SchedulerRayonOverAdapter<P, I>
where
    P: PoolConnection,
    I: Instruments,
{
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        let job_count = JobCount::from(u32::try_from(jobs.len()).unwrap_or(u32::MAX));
        let worker_count = self.worker_count();
        let _guard = SpanGuard::enter_counted(
            &self.instruments,
            SchedulerPoint::Spread,
            job_count,
            worker_count,
        );
        let pool = match self.pool.pool() {
            Ok(pool) => pool,
            Err(error) => {
                self.instruments.outcome(
                    SchedulerPoint::Spread.into(),
                    SchedulerOutcome::Unavailable.into(),
                );
                return Err(error);
            }
        };
        let spread = self.spread_on_pool(pool, jobs, work);
        self.instruments
            .outcome(SchedulerPoint::Spread.into(), SchedulerOutcome::Ran.into());
        Ok(spread)
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        let _guard = SpanGuard::enter(&self.instruments, SchedulerPoint::OnOwner);
        let result = match self.pool.pool() {
            Ok(pool) => run_on_pool_owner(pool, work),
            Err(error) => Err(error),
        };
        let outcome = match &result {
            Ok(_) => SchedulerOutcome::Ran,
            Err(SchedulerError::NoWorkers) => SchedulerOutcome::NoWorkers,
            Err(SchedulerError::Unavailable { .. }) => SchedulerOutcome::Unavailable,
        };
        self.instruments
            .outcome(SchedulerPoint::OnOwner.into(), outcome.into());
        result
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        let active = u32::from(self.worker_count())
            .max(1_u32)
            .min(u32::from(limit));
        let share = JobCount::from(active);
        let slots = vec![share; usize::try_from(active).unwrap_or(0_usize)];
        self.spread(slots, work)
    }
}
