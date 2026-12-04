// Compile probes of outbound/scheduler: its listed interface used the way the moved code uses it.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::ThreadId;

use ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments;
use ryo_measure::{Instruments, InstrumentsOff, OutcomeName, PointName, RowsIn, RowsOut};
use ryo_scheduler::inbound::use_cases::spread::interface::SpreadUseCase;
use ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl;
use ryo_scheduler::inbound::use_cases::workers_to_start::interface::WorkersToStartUseCase;
use ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl;
use ryo_scheduler::outbound::scheduler::factory::{rayon, rayon_over, sequential};
use ryo_scheduler::outbound::scheduler::fixtures::fake::{CountingSchedulerFake, HeapBlocks};
use ryo_scheduler::{
    JobCount, JobNumber, SchedulerError, SchedulerFailure, SchedulerPoint, SchedulerPort, Spread, WorkerCount,
    WorkersAsked,
};

/// The outcome counted when a set ran (constants.rs of the scheduler concept, ledger L3).
const RAN: OutcomeName = OutcomeName("ran");
/// The outcome counted when the port was handed no worker (constants.rs, ledger L3).
const NO_WORKERS: OutcomeName = OutcomeName("no_workers");
/// The outcome counted when the pool could not be built (constants.rs, ledger L3).
const UNAVAILABLE: OutcomeName = OutcomeName("unavailable");

/// Ledger L51 (proof): the spread use case is generic over the kit it keeps (mirrors
/// `pub fn run<I, T, F>(scheduler: &dyn SchedulerPort, workers: usize, jobs: Vec<I>, work: F) -> (Vec<T>, f64)`
/// @d2502dca4:crates/ryo/crates/executor/src/check_session/jobs.rs:11).
fn spread_use_case<I: Instruments>(p: Arc<dyn SchedulerPort>, w: WorkerCount, i: I) -> SpreadUseCaseImpl<I> {
    SpreadUseCaseImpl::new(p, w, i)
}

/// Finding 1 and ledger L51: both use cases keep `I` and are held through their trait bound, as lint holds
/// `LintEnv::Spread` (mirrors `let started = workers_to_start(asked, machine);`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:39).
fn edge_composes(machine: WorkerCount, asked: WorkersAsked) -> Result<Spread<usize>, SchedulerError> {
    let kit = RecordingInstruments::new();
    let sizing: WorkersToStartUseCaseImpl<RecordingInstruments> = WorkersToStartUseCaseImpl::new(machine, kit.clone());
    let workers = sizing.workers_to_start(asked);
    let scheduler: Arc<dyn SchedulerPort> = Arc::new(rayon(workers, kit.clone()));
    let spread = spread_use_case(Arc::clone(&scheduler), workers, kit);
    held_by_lint(&spread)
}

/// Finding 1: a caller holds the use case generically, never as `dyn` (mirrors
/// `let shards: Vec<_> = jobs::run(scheduler, workers, shard_jobs, |shard| {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:193).
fn held_by_lint<S: SpreadUseCase>(spread: &S) -> Result<Spread<usize>, SchedulerError> {
    let shards: Vec<&str> = vec!["a.py", "b.py"];
    spread.spread(shards, str::len)
}

/// Ledger L39 (proof): the cross-file spread is handed the same `WorkerCount`, which is `Copy`
/// (mirrors `let count = workers.max(1);` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:763).
fn same_count(c: WorkerCount) -> WorkerCount {
    let kept = c;
    let _again = c;
    kept
}

/// Ledger L67 and L3: the points test reads the recorded events through measure's one concept (the stub writes no
/// flat re-export of a function), one name per `SchedulerPoint` (mirrors `pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {`
/// @2a207464c:crates/ryo/crates/values/src/profile.rs:113).
fn points_test(kit: &RecordingInstruments) {
    let points = [
        PointName::from(SchedulerPoint::Spread),
        PointName::from(SchedulerPoint::Run),
        PointName::from(SchedulerPoint::Job),
        PointName::from(SchedulerPoint::OnOwner),
        PointName::from(SchedulerPoint::WorkersToStart),
    ];
    ryo_measure::instruments::fixtures::tool_contract::reports_every_point(&kit.events(), &points);
}

/// Findings 2 and 3 (check 2, real Rust): `spread`'s body moved from d2502dca4's `jobs::run`, written to the workspace
/// lints (no `as`, no `expect`, no indexing), entering only `scheduler.spread` (each adapter enters `scheduler.job`):
/// the boxed closures borrow `work: Sync`, `Mutex<Option<J>>` and `Mutex<Option<T>>`, so they are `Send` (mirrors
/// `let mut pool: Vec<Box<dyn FnMut(JobNumber) + Send + '_>> = (0..workers.clamp(1, count.max(1)))`
/// @d2502dca4:crates/ryo/crates/executor/src/check_session/jobs.rs:21).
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
    ) -> Result<Spread<T>, SchedulerError> {
        let start = self.instruments.enter(PointName::from(SchedulerPoint::Spread));
        let count = jobs.len();
        let total = u32::try_from(count).ok();
        assert!(total.is_some(), "at most u32::MAX jobs in one set");
        let jobs: Vec<Mutex<Option<J>>> = jobs.into_iter().map(|job| Mutex::new(Some(job))).collect();
        let slots: Vec<Mutex<Option<T>>> = (0..count).map(|_| Mutex::new(None)).collect();
        let active = usize::try_from(self.workers.0).unwrap_or(usize::MAX).clamp(1, count.max(1));
        let mut pool: Vec<Box<dyn FnMut(JobNumber) + Send + '_>> = (0..active)
            .map(|_| {
                let (work, jobs, slots) = (&work, &jobs, &slots);
                Box::new(move |JobNumber(job): JobNumber| {
                    let at = usize::try_from(job).unwrap_or(usize::MAX);
                    let item = jobs.get(at).and_then(|cell| cell.lock().unwrap_or_else(PoisonError::into_inner).take());
                    assert!(item.is_some(), "a job runs once");
                    if let (Some(item), Some(slot)) = (item, slots.get(at)) {
                        *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(work(item));
                    }
                }) as Box<dyn FnMut(JobNumber) + Send + '_>
            })
            .collect();
        let ran = self.scheduler.run(&mut pool, JobCount(total.unwrap_or(u32::MAX)));
        drop(pool);
        let point = PointName::from(SchedulerPoint::Spread);
        self.instruments.outcome(point, if ran.is_ok() { RAN } else { UNAVAILABLE });
        ran?;
        let values: Option<Vec<T>> =
            slots.into_iter().map(|slot| slot.into_inner().unwrap_or_else(PoisonError::into_inner)).collect();
        assert!(values.is_some(), "every job ran");
        let values = values.unwrap_or_default();
        let made = u64::try_from(values.len()).unwrap_or(u64::MAX);
        self.instruments.leave(start, RowsIn(made), RowsOut(made));
        Ok(Spread { values })
    }
}

/// Note 13 and check 2: an adapter of the port over a pool the caller owns, holding `I` with a hand-written `Debug`
/// (`Instruments` has no `Debug` bound), with build 139's `on_owner` and main's `run` written to the workspace lints
/// (mirrors `job.lock().expect("session owner")();` @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:61).
struct PoolAdapter<I: Instruments> {
    /// The pool the caller owns.
    pool: Arc<rayon::ThreadPool>,
    /// The measuring adapter.
    instruments: I,
    /// The thread each worker slot last ran on, as a realistic shared field.
    seen: Mutex<HashMap<u32, ThreadId>>,
}

impl<I: Instruments> std::fmt::Debug for PoolAdapter<I> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoolAdapter").field("threads", &self.pool.current_num_threads()).finish_non_exhaustive()
    }
}

impl<I: Instruments> SchedulerPort for PoolAdapter<I> {
    fn run(&self, workers: &mut [Box<dyn FnMut(JobNumber) + Send + '_>], count: JobCount) -> Result<(), SchedulerError> {
        let point = PointName::from(SchedulerPoint::Run);
        let start = self.instruments.enter(point);
        if workers.is_empty() {
            self.instruments.outcome(point, NO_WORKERS);
            return Err(SchedulerError::NoWorkers);
        }
        let next = AtomicU32::new(0);
        let used = u64::try_from(workers.len()).unwrap_or(u64::MAX);
        self.pool.scope(|scope| {
            for worker in workers.iter_mut() {
                let (next, instruments, seen) = (&next, &self.instruments, &self.seen);
                scope.spawn(move |_| {
                    loop {
                        let job = next.fetch_add(1, Ordering::Relaxed);
                        if job >= count.0 {
                            break;
                        }
                        let one = instruments.enter(PointName::from(SchedulerPoint::Job));
                        worker(JobNumber(job));
                        instruments.leave(one, RowsIn(1), RowsOut(1));
                        let _was = seen.lock().unwrap_or_else(PoisonError::into_inner).insert(job, std::thread::current().id());
                    }
                });
            }
        });
        self.instruments.outcome(point, RAN);
        self.instruments.leave(start, RowsIn(u64::from(count.0)), RowsOut(used));
        Ok(())
    }

    fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError> {
        let point = PointName::from(SchedulerPoint::OnOwner);
        let start = self.instruments.enter(point);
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
        self.instruments.leave(start, RowsIn(0), RowsOut(0));
        Ok(())
    }
}

/// Note 8: the contract helper takes `&(impl SchedulerPort + ?Sized)`, so the shared-scheduler row runs over
/// `&*Arc<dyn SchedulerPort>` (mirrors `pub fn check(adapter: &impl SchedulerPort, workers: usize) {`
/// @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/fixtures/contract.rs:38).
fn check(adapter: &(impl SchedulerPort + ?Sized), workers: usize) -> Result<(), SchedulerError> {
    let mut started: Vec<Box<dyn FnMut(JobNumber) + Send + '_>> = (0..workers).map(|_| Box::new(|_: JobNumber| {}) as Box<dyn FnMut(JobNumber) + Send + '_>).collect();
    adapter.run(&mut started, JobCount(8))
}

/// Note 8 and check 2: every adapter factory, the caller's pool and the moved spread over one shared scheduler
/// (mirrors `Ok(WorkerPool::from(std::sync::Arc::new(`
/// @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/adapter.rs:82).
fn compose_every_adapter(pool: Arc<rayon::ThreadPool>) -> Result<(), SchedulerError> {
    let shared: Arc<dyn SchedulerPort> = Arc::new(rayon_over(Arc::clone(&pool), InstrumentsOff::new()));
    check(&*shared, 2)?;
    check(&sequential(InstrumentsOff::new()), 1)?;
    let local = PoolAdapter { pool, instruments: InstrumentsOff::new(), seen: Mutex::new(HashMap::new()) };
    check(&local, 2)?;
    let moved = MovedSpread { scheduler: shared, workers: same_count(WorkerCount(2)), instruments: InstrumentsOff::new() };
    let _answers = moved.spread(vec![1_u8, 2, 3], u32::from)?;
    let _failure = SchedulerFailure(Box::from("the pool could not be built"));
    Ok(())
}

/// Note 12: the counting fake records heap blocks per job as `HeapBlocks`, not as a job count (mirrors
/// `pub blocks: Mutex<Vec<u64>>,` @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/fixtures/fake.rs:41).
fn blocks_of(fake: &CountingSchedulerFake) -> u64 {
    fake.blocks.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|HeapBlocks(n)| *n).sum()
}

/// Keeps every probe reachable from one place.
pub fn probes(pool: Arc<rayon::ThreadPool>) -> Result<u64, SchedulerError> {
    let _answers = edge_composes(WorkerCount(8), WorkersAsked(0))?;
    points_test(&RecordingInstruments::new());
    compose_every_adapter(pool)?;
    Ok(blocks_of(&CountingSchedulerFake::default()))
}
