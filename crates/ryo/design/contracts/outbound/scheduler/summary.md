# scheduler: one page

**What it does.** Runs a set of numbered jobs on a fixed number of worker threads. The edge decides how many workers
once; the caller decides how jobs are cut (by file, by shard); each worker keeps its own state between jobs.

**Where that code is today.** `core/src/outbound/scheduler/`: 200 lines plus 144 of test fakes, one rayon adapter
(the one-thread adapter was deleted on the perf branch). Nothing calls `run` in production any more: the proof of
concept spreads its four kinds of jobs with rayon directly (`executor/check_session/jobs.rs`), and the SDK uses only
a tip-only `on_owner` method to pin its thread-local session to one thread. The new crate puts every job set back
through the port, and keeps `on_owner` for that session (build 139's mechanism, kept).
[changed: REVIEW 29 Nov: J3: the page now matches api.txt: two use cases, `on_owner` kept, `spread` answers its CPU]



**How it is measured.** Its services take the measuring kit through `new` (`SpreadUseCaseImpl::new`, `WorkersToStartUseCaseImpl::new`, `factory::rayon`, `factory::rayon_over`, `factory::sequential`) and call it at 5 named points (`scheduler.spread`, `scheduler.run`, `scheduler.job`, `scheduler.on_owner`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (1). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

SIMPLER 29 Nov: `Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that carried them are removed from api.txt. [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API


Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// Once per set of jobs: run them through the scheduler, answers in job order. Built once at the edge with the
// scheduler and the started worker count; hands `run` min(workers, jobs) closures. Lint holds it.
pub trait SpreadUseCase: Send + Sync {
    fn spread<J: Send, T: Send>(&self, jobs: Vec<J>, work: impl Fn(J) -> T + Sync)
        -> Result<Spread<T>, SchedulerError>;
}
pub struct Spread<T> { pub values: Vec<T>, pub child_cpu: ChildCpu }  // child_cpu: CPU of jobs off the calling thread
pub struct ChildCpu(pub f64);                                        // seconds; printed as `worker_cpu`
// Once per run, at the edge: how many workers to start from what was asked (0 = as many as the machine has).
pub trait WorkersToStartUseCase: Send + Sync {
    fn workers_to_start(&self, asked: WorkersAsked) -> WorkerCount;
}
pub struct WorkersAsked(pub usize);
```

### PORTS

```rust
// The port. An edge builds one; `lint` and `project` are handed it.
pub trait SchedulerPort: Send + Sync + Debug {
    /// Once per set of jobs (a phase of a run): each worker closure is called once per job, on one thread.
    fn run(&self, workers: &mut [Box<dyn FnMut(JobNumber) + Send + '_>], count: JobCount)
        -> Result<(), SchedulerError>;
    /// Once per lint call: runs `job` on the pool's owner thread (thread 0), the same thread every time, so lint
    /// reaches its thread-local session. No default body: every adapter and fake answers it.
    fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError>;
}
// The values in those calls.
pub struct JobCount(pub u32);  pub struct JobNumber(pub u32);  pub struct WorkerCount(pub u32);
pub enum SchedulerError { Unavailable { reason: SchedulerFailure }, NoWorkers }
pub struct SchedulerFailure(pub Box<str>);
```

### FACTORIES (not a contract)

```rust
// Once per run, at the edge: the two use cases.
// Each takes the edge's measuring kit `I: Instruments` last (PROFILING 29 Nov). [changed: RECHECK 29 Nov: J3: the kit added]
SpreadUseCaseImpl::new(scheduler: Arc<dyn SchedulerPort>, workers: WorkerCount, instruments: I) -> Self;
WorkersToStartUseCaseImpl::new(machine: WorkerCount, instruments: I) -> Self;   // the edge reads the machine; the crate does no I/O
/// Once per run, at the edge: build the scheduler.
// The factories, at ryo_scheduler::outbound::scheduler::factory, one per adapter directory (TM 28 Nov).
pub fn rayon(workers: WorkerCount, instruments: I) -> impl SchedulerPort;
pub fn rayon_over<P: AsRef<rayon::ThreadPool> + Send + Sync + 'static>(pool: P, instruments: I) -> impl SchedulerPort;
pub fn sequential(instruments: I) -> impl SchedulerPort;
// [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: no real tool here; `InstrumentsRunCountersAdapter` and `thread_cpu()` moved to ryo_profile, `GateKit` withdrawn   // [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
// (the product composes `InstrumentsOff`); `spread`'s `child_cpu` reads the kit's RunCounters slot, `ChildCpu(0.0)` with `InstrumentsOff`.   // [changed: SIMPLER 29 Nov: owner "simplify it"]
pub enum SchedulerPoint { Spread, Run, Job, OnOwner, WorkersToStart }   // the crate's measuring points
// Behind the `fixtures` feature, for other crates' tests: SchedulerFake { outcome: FakeOutcome { Runs, Fails } },
// CountingSchedulerFake { blocks } (heap blocks per job).
```

Jobs are boxed closures (`dyn`) so the SDK can keep one scheduler without a type parameter; that costs one indirect
call per job (per file at most), and routing the proof of concept through the port measured within noise.

## The contract: what it promises

1. **Every job runs exactly once**, and never more jobs at once than there are workers.
2. **A worker stays on one thread for the whole `run`**, so per-thread memory pools are safe to use inside a job.
3. **Thread-bound state is made and dropped inside one job**: the caller drops the closures on its own thread after
   `run` returns, so nothing tied to a worker thread may live in a closure across jobs.
4. **Calling `run` from inside a job of another `run` finishes**: every job runs once, with no deadlock.
5. **The port takes no settings.** The worker count goes to the factory once; no call asks or tells it.
6. **One place spreads jobs.** No other engine crate reaches rayon to run work in parallel.
7. **`on_owner` always lands on one thread**: every call on one scheduler runs on the pool's thread 0, and a `run`
   from inside it finishes.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `scheduler` depends on one Ryo crate, `measure` (the kit); outside crates only `rayon` and `thiserror` (and `dhat` for the test fakes) [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]. Any other import fails to build. `Send`/`Sync` on the port and jobs are checked too. Proposed: `rayon` in no other engine crate's manifest, so nothing else can spread jobs. `spread` reads its clock through the kit; `cpu-time` is not in this crate (`InstrumentsRunCountersAdapter` is ryo_profile's) [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]. [changed: RECHECK 29 Nov: J3: was "depends on no Ryo crate .. `spread`'s clock adds `cpu-time`"] | every build | [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-scheduler` and `nu-hex-scheduler` (both new); `port-takes-no-settings` with its scenario `scheduler-tells-its-worker-count`; drafted: `one-place-spreads-jobs` (only an adapter names rayon) and this crate's `fixtures` under `test-only-features`. | pre-commit and CI |
| Contract tests in the crate | The contract (every job once, never more at once than workers) against both adapters, plus new rows: a `run` from inside `on_owner` at 1, 2 and 10 workers, `on_owner` on one thread every call, a worker stays on one thread, closures dropped on the caller's thread, and the shared `Arc<dyn>` form runs every job once. Adapter and fake tests, `spread` tests (job order, empty set, active count, refusal, allocations, off-thread CPU), 3 `workers_to_start` cases. | `cargo test` |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); instructions in this crate no more than 0.2% worse. The core scheduler bench builds again. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. `on_owner` (the SDK's per-round owner thread). Settled by review B5: **dropped**; nothing calls it once lint keeps no live session.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M19): `on_owner` stays: lint reaches its thread-local session on the pool's owner thread, as build 139 does (inbound/lint decision 4). The pick above is withdrawn.]
2. The same 20-line "run these jobs, collect answers in order" helper is written three times today. Should it live
   here, public, as `spread`? **Yes**: one definition, and any change to how jobs are handed out lands in this crate.
   Accepted 29 Nov (owner: accept all picks for now): the "run these jobs, collect answers in order" helper lives here, public, as `spread`.
   [changed: REVIEW 29 Nov: A2, C1: the pick stands; `spread` is the method of the use case `SpreadUseCase`, the scheduler and the worker count given once at `new`]
3. Pool sizing (`workers_to_start`) sits in `values`, which is being dissolved, with three types for one worker
   count. **Move it here and fold the three into `WorkerCount`.**
   Accepted 29 Nov (owner: accept all picks for now): `workers_to_start` moves here, and the three worker-count types fold into `WorkerCount`.
   [changed: REVIEW 29 Nov: A2, A6: the pick stands; `workers_to_start` is the method of the use case `WorkersToStartUseCase`, the machine's count given at `new`]
4. Keep jobs as boxed closures, or make `run` generic for zero indirect calls? A generic `run` stops the SDK holding
   one scheduler without a type parameter. **Keep the boxed closures**; the cost measured within noise.
   Accepted 29 Nov (owner: accept all picks for now): jobs stay boxed closures.
5. Two other "run these jobs" contracts exist: the benchmark crate's (a thread per task, so waiting tasks can't
   deadlock) and the Rust language's private one (a language may only import `language`). **Leave both where they
   are**; they are different contracts, carried by the benchmarks and languages sheets.
   Accepted 29 Nov (owner: accept all picks for now): the benchmark crate's and the Rust language's "run these jobs" contracts stay where they are.
6. The store imports `WorkerCount` from here: one outbound crate importing another, which the plan's import rules
   don't list. **Allow same-layer imports when there is no loop** (the scheduler imports nothing, so none can
   form); otherwise `WorkerCount` moves to a shared domain crate.
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (the store imports `WorkerCount` from here), written into the plan.
7. The SDK must hold a scheduler in a struct field, but the factories return an unnameable `impl SchedulerPort`.
   **Hold it as `Arc<dyn SchedulerPort>`** (one indirect call per set) rather than making the rayon adapter's type public;
   TM 28 Nov: the blanket `Arc<P>` impl goes (`no-sync-in-public-api`), a holder passes `&*pool` (`spread` takes `?Sized`).
   Accepted 29 Nov (owner: accept all picks for now): the SDK holds the scheduler as `Arc<dyn SchedulerPort>`; no blanket `Arc<P>` impl, a holder passes `&*pool`.
   [changed: REVIEW 29 Nov: C1: `SpreadUseCaseImpl::new` takes the `Arc<dyn SchedulerPort>`, so nobody passes `&*pool` per call]

**Full detail for a builder:** `sheet.md` (about 520 lines) and `api.txt` (about 190 lines; 113 public lines). [changed: RECHECK 29 Nov: J3: recounted] You don't need them to decide.
