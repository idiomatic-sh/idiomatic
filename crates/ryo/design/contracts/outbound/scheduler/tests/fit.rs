//! Compile probes of outbound/scheduler: its listed interface used the way the moved code uses it.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use instrumentation::{Instruments, OutcomeName, PointName, MeasurementCount};
use ryo_scheduler::inbound::use_cases::spread::interface::SpreadUseCase;
use ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl;
use ryo_scheduler::inbound::use_cases::workers_to_start::interface::WorkersToStartUseCase;
use ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl;
use ryo_scheduler::outbound::scheduler::factory::{rayon, rayon_over, sequential};
use ryo_scheduler::{
    JobCount, JobNumber, SchedulerError, SchedulerFailure, SchedulerPort, Spread, WorkerCount,
    WorkersAsked,
};

/// Job extent owning its start until return or unwind (build 139 jobs.rs:11-15).
struct Extent<'a, I: Instruments, const N: usize> {
    /// The measuring adapter that issued the token.
    kit: &'a I,
    /// Taken exactly once by Drop.
    token: Option<I::Start>,
    /// Counts already held by the caller.
    counts: [MeasurementCount; N],
}

/// Completed the call successfully.
const RAN: OutcomeName = instrumentation::outcome_literal(b"ran");
/// No closure supplied.
const NO_WORKERS: OutcomeName = instrumentation::outcome_literal(b"no_workers");
/// Pool refused the call.
const UNAVAILABLE: OutcomeName = instrumentation::outcome_literal(b"unavailable");
impl<'a, I: Instruments, const N: usize> Extent<'a, I, N> {
    /// Enter on this thread and close with the specified rows.
    fn enter(kit: &'a I, point: PointName, counts: [MeasurementCount; N]) -> Self {
        Self { kit, token: Some(kit.enter(point)), counts }
    }
}

impl<I: Instruments, const N: usize> Drop for Extent<'_, I, N> {
    fn drop(&mut self) {
        if let Some(start) = self.token.take() {
            self.kit.leave(start, &self.counts);
        }
    }
}

/// K4 L51: compose the measured ordered spread at the edge (d2502dca4 jobs.rs:11).
fn spread_use_case<I: Instruments>(p: Arc<dyn SchedulerPort>, w: WorkerCount, i: I) -> SpreadUseCaseImpl<I> {
    SpreadUseCaseImpl::new(p, w, i)
}

/// K4 L39/L51: reuse the Copy width for both constructors, resolve sizing and enter the pool before sharing one port with lint (2a207464c composition.rs:43).
fn edge_composes(machine: WorkerCount, asked: WorkersAsked) -> Result<Spread<usize>, SchedulerError> {
    let kit = LocalLog::default();
    let sizing: WorkersToStartUseCaseImpl<LocalLog> = WorkersToStartUseCaseImpl::new(machine, kit.clone());
    let workers = sizing.workers_to_start(asked);
    let scheduler: Arc<dyn SchedulerPort> = Arc::new(rayon(workers, kit.clone()));
    let mut entered = false;
    scheduler.on_owner(&mut || entered = true)?;
    assert!(entered);
    let spread = spread_use_case(Arc::clone(&scheduler), workers, kit.clone());
    let answers = held_by_lint(&spread);
    points_test(&kit);
    Ok(answers)
}

/// K4: spread borrowed shards through the generic use case (d2502dca4 check_session/worker.rs:197).
fn held_by_lint<S: SpreadUseCase>(spread: &S) -> Spread<usize> {
    let shards = vec!["one", "second"];
    spread.spread(shards, str::len)
}

/// K4 L67/L3: read the six measured extents from one history (2a207464c values/src/profile.rs:113).
fn points_test(kit: &LocalLog) {
    let log = kit.0.lock().unwrap_or_else(PoisonError::into_inner);
    let mut counts = std::collections::HashMap::new();
    for &(point, thread, entering) in log.iter() {
        let (enters, leaves) = counts.entry((point, thread)).or_insert((0_u64, 0_u64));
        if entering { *enters += 1; } else { *leaves += 1; }
    }
    for point in [SPREAD, RUN, JOB, OFF_OWNER, ON_OWNER, SIZING] {
        assert!(counts.keys().any(|&(seen, _)| seen == point));
    }
    assert!(counts.values().all(|(enters, leaves)| enters == leaves));
}

/// K4: lend borrowing workers, dispatch once and collect moved values in admission order (d2502dca4 jobs.rs:17-46).
struct MovedSpread<I: Instruments> {
    /// The edge's one scheduler.
    scheduler: Arc<dyn SchedulerPort>,
    /// The started worker count.
    workers: WorkerCount,
    /// The measuring adapter, kept generic.
    instruments: I,
}

impl<I: Instruments> SpreadUseCase for MovedSpread<I> {
    fn spread<J: Send, T: Send>(
        &self,
        jobs: Vec<J>,
        work: impl Fn(J) -> T + Sync,
    ) -> Spread<T> {
        let _span = Extent::enter(&self.instruments, SPREAD, []);
        let count = jobs.len();
        let total = u32::try_from(count).ok();
        assert!(total.is_some(), "at most u32::MAX jobs in one set");
        let jobs: Vec<Mutex<Option<J>>> = jobs.into_iter().map(|job| Mutex::new(Some(job))).collect();
        let slots: Vec<Mutex<Option<T>>> = (0..count).map(|_| Mutex::new(None)).collect();
        let active = usize::try_from(u32::from(self.workers)).unwrap_or(usize::MAX).clamp(1, count.max(1));
        let mut pool: Vec<Box<dyn FnMut(JobNumber) + Send + '_>> = (0..active)
            .map(|_| -> Box<dyn FnMut(JobNumber) + Send + '_> {
                let (work, jobs, slots) = (&work, &jobs, &slots);
                Box::new(move |job: JobNumber| {
                    let at = usize::try_from(u32::from(job)).unwrap_or(usize::MAX);
                    let item = jobs.get(at).and_then(|cell| cell.lock().unwrap_or_else(PoisonError::into_inner).take());
                    assert!(item.is_some(), "a job runs once");
                    if let (Some(item), Some(slot)) = (item, slots.get(at)) {
                        *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(work(item));
                    }
                })
            })
            .collect();
        let ran = self.scheduler.run(&mut pool, JobCount::from(total.unwrap_or(u32::MAX)));
        drop(pool);
        let point = SPREAD;
        if let Err(error) = &ran {
            let outcome = match error {
                SchedulerError::NoWorkers => NO_WORKERS,
                SchedulerError::Unavailable { .. } => UNAVAILABLE,
            };
            self.instruments.outcome(point, outcome);
            assert!(ran.is_ok(), "the scheduler runs the jobs: {error:?}");
        }
        let mut values = Vec::with_capacity(count);
        for slot in slots {
            let value = slot.into_inner().unwrap_or_else(PoisonError::into_inner);
            assert!(value.is_some(), "every job ran");
            values.extend(value);
        }
        self.instruments.outcome(point, RAN);
        Spread { values }
    }
}

/// K4: dispatch on the supplied pool with kit-independent Debug (2a207464c rayon/adapter.rs:50-65).
struct PoolAdapter<I: Instruments> {
    /// The pool the caller owns.
    pool: Arc<rayon::ThreadPool>,
    /// The measuring adapter.
    instruments: I,
}

impl<I: Instruments> std::fmt::Debug for PoolAdapter<I> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoolAdapter").field("threads", &self.pool.current_num_threads()).finish_non_exhaustive()
    }
}

impl<I: Instruments> SchedulerPort for PoolAdapter<I> {
    fn run(&self, workers: &mut [Box<dyn FnMut(JobNumber) + Send + '_>], count: JobCount) -> Result<(), SchedulerError> {
        let point = RUN;
        let count = u32::from(count);
        let supplied = u64::try_from(workers.len()).unwrap_or(u64::MAX);
        let _span = Extent::enter(&self.instruments, RUN, row_counts(u64::from(count).into(), supplied.into()));
        if workers.is_empty() {
            self.instruments.outcome(point, NO_WORKERS);
            return Err(SchedulerError::NoWorkers);
        }
        let ordinary = u32::try_from(workers.len()).ok().and_then(|w| count.checked_add(w)).is_some();
        let next = AtomicU32::new(0);
        let caller = std::thread::current().id();
        self.pool.scope(|scope| {
            for worker in workers {
                let next = &next;
                let kit = &self.instruments;
                scope.spawn(move |_| {
                    let off_owner = std::thread::current().id() != caller;
                    let mut dispatch = |job| {
                        let _job = Extent::enter(kit, JOB, []);
                        let _off = off_owner.then(|| Extent::enter(kit, OFF_OWNER, row_counts(0.into(), 0.into())));
                        worker(JobNumber::from(job));
                    };
                    if ordinary {
                        loop {
                            let job = next.fetch_add(1, Ordering::Relaxed);
                            if job >= count { break; }
                            dispatch(job);
                        }
                    } else {
                        while let Ok(job) = claim(next, count) {
                            dispatch(job);
                        }
                    }
                });
            }
        });
        self.instruments.outcome(point, RAN);
        Ok(())
    }

    fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError> {
        let point = ON_OWNER;
        let _span = Extent::enter(&self.instruments, ON_OWNER, []);
        if self.pool.current_thread_index() == Some(0) {
            job();
        } else if self.pool.current_num_threads() == 1 {
            self.pool.install(job);
        } else {
            let job = Mutex::new(job);
            self.pool.broadcast(|worker| {
                if worker.index() == 0 {
                    (*job.lock().unwrap_or_else(PoisonError::into_inner))();
                }
            });
        }
        self.instruments.outcome(point, RAN);
        Ok(())
    }
}

/// K4 #10: bounded claim at the representational limit (f4ae3bd802 rayon/adapter.rs:66).
fn claim(next: &AtomicU32, count: u32) -> Result<u32, u32> {
    let mut at = next.load(Ordering::Relaxed);
    while at < count {
        match next.compare_exchange_weak(at, at + 1, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(previous) => return Ok(previous),
            Err(current) => at = current,
        }
    }
    Err(at)
}

/// K4 #10: two claimants drain the last representable job once (f4ae3bd802 rayon/adapter.rs:66).
#[test]
fn exhaustion() {
    let next = AtomicU32::new(u32::MAX - 1);
    std::thread::scope(|scope| {
        let other = scope.spawn(|| claim(&next, u32::MAX));
        let here = claim(&next, u32::MAX);
        let there = other.join().ok();
        let last = Ok(u32::MAX - 1);
        let exhausted = Err(u32::MAX);
        assert!((here == last && there == Some(exhausted)) || (here == exhausted && there == Some(last)));
    });
    assert_eq!(claim(&next, u32::MAX), Err(u32::MAX));
}

/// K4: exercise an erased port by dereference, counting each submitted ID (f4ae3bd802 fixtures/contract.rs:38).
fn check(adapter: &(impl SchedulerPort + ?Sized), workers: usize) -> Result<(), SchedulerError> {
    let hits: [AtomicU32; 8] = Default::default();
    let mut started: Vec<_> = (0..workers).map(|_| -> Box<dyn FnMut(JobNumber) + Send + '_> {
        Box::new(|id| {
            let at = usize::try_from(u32::from(id)).unwrap_or(usize::MAX);
            assert!(hits.get(at).is_some_and(|hit| hit.fetch_add(1, Ordering::Relaxed) == 0));
        })
    }).collect();
    adapter.run(&mut started, JobCount::from(8_u32))?;
    assert!(hits.iter().all(|hit| hit.load(Ordering::Relaxed) == 1));
    Ok(())
}

/// K4 P2.30: dispatch on the supplied pool and retain ordered results (2a207464c local/adapter.rs:82).
fn compose_every_adapter(pool: Arc<rayon::ThreadPool>) -> Result<(), SchedulerError> {
    let shared: Arc<dyn SchedulerPort> = Arc::new(rayon_over(Arc::clone(&pool), LocalOff));
    check(&*shared, 2)?;
    check(&sequential(LocalOff), 1)?;
    let local = PoolAdapter { pool, instruments: LocalOff };
    check(&local, 2)?;
    let moved = MovedSpread { scheduler: shared, workers: WorkerCount::from(2_u32), instruments: LocalOff };
    assert_eq!(moved.spread(vec![1_u8, 2, 3], u32::from).values, vec![1, 2, 3]);
    let failure = SchedulerFailure::from(String::from("the pool could not be built"));
    assert_eq!(failure.to_string(), String::from(failure));
    Ok(())
}

/// K4 #2: real integration-test driver for the callers and adapters (d2502dca4 jobs.rs:17-46).
pub fn probes(pool: Arc<rayon::ThreadPool>) -> Result<(), SchedulerError> {
    assert_eq!(edge_composes(8_u32.into(), 0_usize.into())?.values, vec![3, 6]);
    caller_affinity(Arc::clone(&pool))?;
    refusal_and_reuse();
    counts();
    let kit = LocalOff;
    let port = Arc::new(sequential(kit));
    check(&*port, 1)?;
    let width = WorkerCount::from(2_u32);
    let spread = SpreadUseCaseImpl::new(port, width, kit);
    let sizing = WorkersToStartUseCaseImpl::new(width, kit);
    let values = spread.spread(vec![1_u8], u32::from);
    assert!(debug_surface(values, spread, sizing).contains("values"));
    drop_on_caller(&PoolAdapter { pool: Arc::clone(&pool), instruments: kit })?;
    compose_every_adapter(pool)?;
    Ok(())
}

/// K4 #2: format both composed services and the ordered answer (d2502dca4 jobs.rs:44-46).
fn debug_surface<I: Instruments + std::fmt::Debug, T: std::fmt::Debug>(
    answers: Spread<T>, spread: SpreadUseCaseImpl<I>, sizing: WorkersToStartUseCaseImpl<I>,
) -> String {
    format!("{answers:?} {spread:?} {sizing:?}")
}

/// K4 #13: two callers reach their own inline thread or worker zero of this exact pool (2a207464c rayon/adapter.rs:53).
fn caller_affinity(pool: Arc<rayon::ThreadPool>) -> Result<(), SchedulerError> {
    let kit = LocalOff;
    let pooled = rayon_over(Arc::clone(&pool), kit);
    let inline = sequential(kit);
    std::thread::scope(|scope| {
        let check_caller = || {
            let caller = std::thread::current().id();
            let mut observations = Vec::new();
            pooled.on_owner(&mut || observations.push((pool.current_thread_index(), std::thread::current().id())))?;
            let owner = observations.first().copied();
            assert!(owner.is_some_and(|(index, id)| index == Some(0) && id != caller));
            let mut inline_id = None;
            inline.on_owner(&mut || inline_id = Some(std::thread::current().id()))?;
            assert_eq!(inline_id, Some(caller));
            Ok::<_, SchedulerError>(owner)
        };
        let other = scope.spawn(check_caller);
        let here = check_caller()?;
        assert_eq!(other.join().ok(), Some(Ok(here)));
        Ok(())
    })
}

/// Findings 4, 9 and 10: the public port exposes exact refusal variants, while successful inline spread is reusable
/// after catching a callback panic (d2502dca4 jobs.rs:34-35, main fixtures/fake.rs:23).
fn refusal_and_reuse() {
    let zero = JobCount::from(0_u32);
    assert_eq!(sequential(LocalOff).run(&mut [], zero), Err(SchedulerError::NoWorkers));
    let unavailable = SchedulerError::Unavailable { reason: String::from("pool refused").into() };
    for error in [SchedulerError::NoWorkers, unavailable] {
        let port = Refusal(error.clone());
        assert_eq!(port.run(&mut [], zero), Err(error.clone()));
        let expected = format!("the scheduler runs the jobs: {error:?}");
        let spread = SpreadUseCaseImpl::new(Arc::new(port), 1_u32.into(), LocalOff);
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| spread.spread(vec![1_u8], u32::from)));
        assert_eq!(caught.err().and_then(|p| p.downcast::<String>().ok()).as_deref(), Some(&expected));
    }
    let spread = MovedSpread {
        scheduler: Arc::new(sequential(LocalOff)),
        workers: WorkerCount::from(1_u32),
        instruments: LocalOff,
    };
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        spread.spread(vec![0_u8], |job| assert_ne!(job, 0))
    }));
    assert!(caught.is_err());
    assert_eq!(spread.spread(vec![1_u8, 2], u32::from).values, vec![1, 2]);
}

/// Local refusal lets spread exercise its error path without exposing a test adapter.
#[derive(Debug)]
struct Refusal(SchedulerError);
impl SchedulerPort for Refusal {
    fn run(&self, _: &mut [Box<dyn FnMut(JobNumber) + Send + '_>], _: JobCount) -> Result<(), SchedulerError> {
        Err(self.0.clone())
    }
    fn on_owner(&self, _: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError> {
        self.run(&mut [], 0_u32.into())
    }
}

/// Test-local zero-cost kit for unmetered contracts and benchmarks.
#[derive(Clone, Copy, Debug)]
struct LocalOff;
impl Instruments for LocalOff {
    type Start = ();
    fn enter(&self, _: PointName) {}
    fn leave(&self, _: (), _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// Record the point and thread on both sides of each measured extent.
#[derive(Clone, Debug, Default)]
struct LocalLog(Arc<Mutex<Vec<(PointName, std::thread::ThreadId, bool)>>>);
impl Instruments for LocalLog {
    type Start = (PointName, std::thread::ThreadId);
    fn enter(&self, point: PointName) -> Self::Start {
        let thread = std::thread::current().id();
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push((point, thread, true));
        (point, thread)
    }
    fn leave(&self, (point, thread): Self::Start, _: &[MeasurementCount]) {
        assert_eq!(thread, std::thread::current().id());
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push((point, thread, false));
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// Stable name observed by the probe.
const SPREAD: PointName = instrumentation::point_literal(b"scheduler.spread");
/// Stable name observed by the probe.
const JOB: PointName = instrumentation::point_literal(b"scheduler.job");
/// Stable name observed by the probe.
const RUN: PointName = instrumentation::point_literal(b"scheduler.run");
/// Stable name observed by the probe.
const SIZING: PointName = instrumentation::point_literal(b"scheduler.workers_to_start");
/// Stable name observed by the probe.
const ON_OWNER: PointName = instrumentation::point_literal(b"scheduler.on_owner");
/// K4 M1.5: static name of the off-caller CPU point (2a207464c jobs.rs:13).
const OFF_OWNER: PointName = instrumentation::point_literal(b"scheduler.off_owner_job");

/// K4 M2.99: round-trip job and worker counts (2a207464c scheduler/types.rs:4-14).
fn counts() {
    assert_eq!(usize::from(WorkersAsked::from(3_usize)), 3);
    assert_eq!(u32::from(WorkerCount::from(4_u32)), 4);
    assert_eq!(u32::from(JobCount::from(u32::MAX)), u32::MAX);
    assert_eq!(u32::from(JobNumber::from(0_u32)), 0);
}

/// K4 #2: exercise public wiring and actual callbacks in the real test crate (d2502dca4 jobs.rs:21-36).
#[test]
fn scheduler_contract() -> Result<(), Box<dyn std::error::Error>> {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build()?;
    probes(Arc::new(pool))?;
    Ok(())
}

/// K4 #12: the owner can drop the closure capture after join (d2502dca4 jobs.rs:36).
fn drop_on_caller(port: &impl SchedulerPort) -> Result<(), SchedulerError> {
    /// Observe the destruction of the closure capture.
    struct Witness<'a>(&'a Mutex<Vec<std::thread::ThreadId>>);
    impl Drop for Witness<'_> {
        fn drop(&mut self) {
            self.0.lock().unwrap_or_else(PoisonError::into_inner).push(std::thread::current().id());
        }
    }
    let drops = Mutex::new(Vec::new());
    let witness = Witness(&drops);
    let mut workers: Vec<Box<dyn FnMut(JobNumber) + Send + '_>> = vec![Box::new(move |_| {
        std::hint::black_box(&witness);
    })];
    port.run(&mut workers, 1_u32.into())?;
    assert!(drops.lock().unwrap_or_else(PoisonError::into_inner).is_empty());
    drop(workers);
    assert_eq!(*drops.lock().unwrap_or_else(PoisonError::into_inner), vec![std::thread::current().id()]);
    Ok(())
}

/// The two counters this Ryo operation reports.
fn row_counts(input: instrumentation::CountAmount, output: instrumentation::CountAmount) -> [MeasurementCount; 2] {
    use instrumentation::count_literal;
    [
        MeasurementCount { name: count_literal(b"rows_in"), value: input },
        MeasurementCount { name: count_literal(b"rows_out"), value: output },
    ]
}
