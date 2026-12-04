// Compile probes of outbound/scheduler: its listed interface used the way the moved code uses it.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments;
use ryo_measure::{Instruments, InstrumentsOff, OutcomeName, PointName, RowsIn, RowsOut};
use ryo_scheduler::inbound::use_cases::spread::interface::SpreadUseCase;
use ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl;
use ryo_scheduler::inbound::use_cases::workers_to_start::interface::WorkersToStartUseCase;
use ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl;
use ryo_scheduler::outbound::scheduler::factory::{rayon, rayon_over, sequential};
use ryo_scheduler::outbound::scheduler::fixtures::fake::CountingSchedulerFake;
use ryo_scheduler::{
    JobCount, JobNumber, SchedulerError, SchedulerFailure, SchedulerPoint, SchedulerPort, Spread, WorkerCount,
    WorkersAsked,
};

/// Job extent owning its start until return or unwind (build 139 jobs.rs:11-15).
struct Extent<'a, I: Instruments> {
    /// The measuring adapter that issued the token.
    kit: &'a I,
    /// Taken exactly once by Drop.
    token: Option<I::Start>,
    /// Counts already held by the caller.
    rows: (RowsIn, RowsOut),
}

impl<'a, I: Instruments> Extent<'a, I> {
    /// Completed the call successfully.
    const RAN: OutcomeName = OutcomeName::literal(b"ran");
    /// No closure supplied.
    const NO_WORKERS: OutcomeName = OutcomeName::literal(b"no_workers");
    /// Pool refused the call.
    const UNAVAILABLE: OutcomeName = OutcomeName::literal(b"unavailable");
    /// Enter on this thread and close with the specified rows.
    fn enter(kit: &'a I, point: SchedulerPoint, input: u64, output: u64) -> Self {
        Self { kit, token: Some(kit.enter(point.into())), rows: (input.into(), output.into()) }
    }
}

impl<I: Instruments> Drop for Extent<'_, I> {
    fn drop(&mut self) {
        if let Some(start) = self.token.take() {
            self.kit.leave(start, self.rows.0, self.rows.1);
        }
    }
}

/// Ledger L51 (proof): the spread use case is generic over the kit it keeps (mirrors
/// `pub fn run<I, T, F>(scheduler: &dyn SchedulerPort, workers: usize, jobs: Vec<I>, work: F) -> (Vec<T>, f64)`
/// @d2502dca4:crates/ryo/crates/executor/src/check_session/jobs.rs:11).
fn spread_use_case<I: Instruments>(p: Arc<dyn SchedulerPort>, w: WorkerCount, i: I) -> SpreadUseCaseImpl<I> {
    SpreadUseCaseImpl::new(p, w, i)
}

/// Finding 1 and ledger L51: both use cases keep `I` and are held through their trait bound, as lint holds
/// `LintEnv::Spread` (mirrors `ryo_values::domain::runs::service::workers_to_start(`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:43).
fn edge_composes(machine: WorkerCount, asked: WorkersAsked) -> Result<Spread<usize>, SchedulerError> {
    let kit = RecordingInstruments::new();
    let sizing: WorkersToStartUseCaseImpl<RecordingInstruments> = WorkersToStartUseCaseImpl::new(machine, kit.clone());
    let workers = sizing.workers_to_start(asked);
    let scheduler: Arc<dyn SchedulerPort> = Arc::new(rayon(workers, kit.clone()));
    scheduler.on_owner(&mut || {})?;
    let spread = spread_use_case(Arc::clone(&scheduler), workers, kit.clone());
    let answers = held_by_lint(&spread)?;
    points_test(&kit);
    Ok(answers)
}

/// Finding 1: a caller holds the use case generically, never as `dyn` (mirrors
/// `let (results, children) = jobs::run(scheduler, count, shards.iter().map(Vec::as_slice).collect(), |shard| {`
/// @d2502dca4:crates/ryo/crates/executor/src/check_session/worker.rs:197).
fn held_by_lint<S: SpreadUseCase>(spread: &S) -> Result<Spread<usize>, SchedulerError> {
    let shards: Vec<&str> = vec!["a.py", "b.py"];
    spread.spread(shards, str::len)
}

/// Ledger L39 (proof): WorkerCount is Copy
/// (mirrors `let workers = self.workers.map_or(1, std::num::NonZeroUsize::get);` @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:763).
fn same_count(c: WorkerCount) -> WorkerCount {
    let kept = c;
    let _again = c;
    kept
}

/// Ledger L67 and L3: the points test reads the recorded events through measure's one concept (also available at the crate root), one name per `SchedulerPoint` (mirrors `pub fn leave(start: ThreadTime, kind: &str, rows: usize, ran: bool) {`
/// @2a207464c:crates/ryo/crates/values/src/profile.rs:113).
fn points_test(kit: &RecordingInstruments) {
    let points = [
        PointName::from(SchedulerPoint::Spread),
        PointName::from(SchedulerPoint::Run),
        PointName::from(SchedulerPoint::Job),
        PointName::from(SchedulerPoint::OffOwnerJob),
        PointName::from(SchedulerPoint::OnOwner),
        PointName::from(SchedulerPoint::WorkersToStart),
    ];
    ryo_measure::reports_every_point(&kit.events(), &points);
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
        let _span = Extent::enter(&self.instruments, SchedulerPoint::Spread, 0, 0);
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
        let point = PointName::from(SchedulerPoint::Spread);
        if let Err(error) = ran {
            let outcome = match &error {
                SchedulerError::NoWorkers => Extent::<I>::NO_WORKERS,
                SchedulerError::Unavailable { .. } => Extent::<I>::UNAVAILABLE,
            };
            self.instruments.outcome(point, outcome);
            return Err(error);
        }
        let mut values = Vec::with_capacity(count);
        for slot in slots {
            let value = slot.into_inner().unwrap_or_else(PoisonError::into_inner);
            assert!(value.is_some(), "every job ran");
            values.extend(value);
        }
        self.instruments.outcome(point, Extent::<I>::RAN);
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
}

impl<I: Instruments> std::fmt::Debug for PoolAdapter<I> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoolAdapter").field("threads", &self.pool.current_num_threads()).finish_non_exhaustive()
    }
}

impl<I: Instruments> SchedulerPort for PoolAdapter<I> {
    fn run(&self, workers: &mut [Box<dyn FnMut(JobNumber) + Send + '_>], count: JobCount) -> Result<(), SchedulerError> {
        let point = PointName::from(SchedulerPoint::Run);
        let count = u32::from(count);
        let supplied = u64::try_from(workers.len()).unwrap_or(u64::MAX);
        let _span = Extent::enter(&self.instruments, SchedulerPoint::Run, u64::from(count), supplied);
        if workers.is_empty() {
            self.instruments.outcome(point, Extent::<I>::NO_WORKERS);
            return Err(SchedulerError::NoWorkers);
        }
        let next = AtomicU32::new(0);
        let caller = std::thread::current().id();
        self.pool.scope(|scope| {
            for worker in workers {
                let next = &next;
                let kit = &self.instruments;
                scope.spawn(move |_| {
                    let off_owner = std::thread::current().id() != caller;
                    while let Ok(job) = claim(next, count) {
                        let _job = Extent::enter(kit, SchedulerPoint::Job, 0, 0);
                        let _off = off_owner.then(|| Extent::enter(kit, SchedulerPoint::OffOwnerJob, 0, 0));
                        worker(JobNumber::from(job));
                    }
                });
            }
        });
        self.instruments.outcome(point, Extent::<I>::RAN);
        Ok(())
    }

    fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError> {
        let point = PointName::from(SchedulerPoint::OnOwner);
        let _span = Extent::enter(&self.instruments, SchedulerPoint::OnOwner, 0, 0);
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
        self.instruments.outcome(point, Extent::<I>::RAN);
        Ok(())
    }
}

/// Finding 1: exhaustion is terminal for every claimant (main rayon/adapter.rs:66).
fn claim(next: &AtomicU32, count: u32) -> Result<u32, u32> {
    next.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |at| (at < count).then(|| at + 1))
}

/// Two claimants at the final valid ID can never receive the same job.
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

/// Note 8: the contract helper takes `&(impl SchedulerPort + ?Sized)`, so the shared-scheduler row runs over
/// `&*Arc<dyn SchedulerPort>` (mirrors `pub fn check(adapter: &impl SchedulerPort, workers: usize) {`
/// @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/fixtures/contract.rs:38).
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

/// Note 8 and check 2: every adapter factory, the caller's pool and the moved spread over one shared scheduler
/// (mirrors `Ok(WorkerPool::from(std::sync::Arc::new(`
/// @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/adapter.rs:82).
fn compose_every_adapter(pool: Arc<rayon::ThreadPool>) -> Result<(), SchedulerError> {
    let shared: Arc<dyn SchedulerPort> = Arc::new(rayon_over(Arc::clone(&pool), InstrumentsOff::new()));
    check(&*shared, 2)?;
    check(&sequential(InstrumentsOff::new()), 1)?;
    let local = PoolAdapter { pool, instruments: InstrumentsOff::new() };
    check(&local, 2)?;
    let moved = MovedSpread { scheduler: shared, workers: same_count(WorkerCount::from(2_u32)), instruments: InstrumentsOff::new() };
    let _answers = moved.spread(vec![1_u8, 2, 3], u32::from)?;
    let _failure = SchedulerFailure(Box::from("the pool could not be built"));
    Ok(())
}

/// Note 12: the counting fake records heap blocks per job as `HeapBlocks`, not as a job count (mirrors
/// `pub blocks: Mutex<Vec<u64>>,` @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/fixtures/fake.rs:41).
fn blocks_of(fake: &CountingSchedulerFake) -> u64 {
    fake.blocks.lock().unwrap_or_else(PoisonError::into_inner).iter().copied().map(u64::from).sum()
}

/// Keeps every probe reachable from one place.
pub fn probes(pool: Arc<rayon::ThreadPool>) -> Result<u64, SchedulerError> {
    let _answers = edge_composes(WorkerCount::from(8_u32), WorkersAsked::from(0_usize))?;
    assert_eq!(u32::from(WorkerCount::from(4_u32)), 4);
    caller_affinity(Arc::clone(&pool))?;
    refusal_and_reuse()?;
    counts();
    compose_every_adapter(pool)?;
    Ok(blocks_of(&CountingSchedulerFake::default()))
}

/// Finding 20: callers can format the returned values and both public services with a Debug kit.
fn debug_surface<I: Instruments + std::fmt::Debug, T: std::fmt::Debug>(
    answers: Spread<T>, spread: SpreadUseCaseImpl<I>, sizing: WorkersToStartUseCaseImpl<I>,
) -> String {
    format!("{answers:?} {spread:?} {sizing:?}")
}

/// Findings 2 and 16: two independent callers reach worker zero of the supplied pool, or their own inline thread.
/// The pooled test names the pool whose identity matters (2a207464c rayon/adapter.rs:53).
fn caller_affinity(pool: Arc<rayon::ThreadPool>) -> Result<(), SchedulerError> {
    let kit = InstrumentsOff::new();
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
fn refusal_and_reuse() -> Result<(), SchedulerError> {
    use ryo_scheduler::outbound::scheduler::fixtures::fake::{FailingSchedulerFake, SchedulerFake};
    let zero = JobCount::from(0_u32);
    assert_eq!(SchedulerFake.run(&mut [], zero), Err(SchedulerError::NoWorkers));
    let refused = FailingSchedulerFake.run(&mut [], zero);
    let failed = MovedSpread {
        scheduler: Arc::new(FailingSchedulerFake), workers: WorkerCount::from(1_u32), instruments: InstrumentsOff::new(),
    };
    assert_eq!(failed.spread(vec![1_u8], u32::from).err(), refused.err());
    let spread = MovedSpread {
        scheduler: Arc::new(sequential(InstrumentsOff::new())),
        workers: WorkerCount::from(1_u32),
        instruments: InstrumentsOff::new(),
    };
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        spread.spread(vec![0_u8], |job| assert_ne!(job, 0))
    }));
    assert!(caught.is_err());
    assert_eq!(spread.spread(vec![1_u8, 2], u32::from)?.values, vec![1, 2]);
    Ok(())
}

/// Finding 3: sibling adapter and fixture modules can use the shared success check over an erased port.
/// This models main rayon/adapter_test.rs:6 with crate-only visibility.
#[cfg(test)]
mod fixtures {
    /// Only sibling tests inside this crate can use the shared cases.
    pub(crate) mod contract {
        /// Run actual coverage checks without exposing the private case data.
        pub(crate) fn check(port: &(impl super::super::SchedulerPort + ?Sized)) -> Result<(), super::super::SchedulerError> {
            super::super::check(port, 2)
        }
    }
}

/// Calls the helper by the same sibling path as the adapter test.
#[cfg(test)]
fn sibling_fixture(port: &dyn SchedulerPort) -> Result<(), SchedulerError> {
    fixtures::contract::check(port)
}

/// M1.5: type-check a static point spelling and raw conversions against the opaque measurement types.
struct Literals<const N: usize>;

impl<const N: usize> Literals<N> {
    /// Stable name emitted for invocation-relative worker CPU.
    const OFF_OWNER: PointName = PointName::literal(b"scheduler.off_owner_job");
}

/// M2.99: exercise every private-count conversion used by callers.
fn counts() {
    use ryo_scheduler::outbound::scheduler::fixtures::fake::HeapBlocks;
    assert_eq!(usize::from(WorkersAsked::from(3_usize)), 3);
    assert_eq!(u32::from(WorkerCount::from(4_u32)), 4);
    assert_eq!(u32::from(JobCount::from(u32::MAX)), u32::MAX);
    assert_eq!(u32::from(JobNumber::from(0_u32)), 0);
    assert_eq!(u64::from(HeapBlocks::from(7_u64)), 7);
}
