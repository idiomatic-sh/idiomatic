# scheduler: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.20 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.19 | the crate's build | open |

## 1. Purpose

The scheduler runs a set of numbered jobs on a fixed number of worker threads. It is the one place in the engine that
spreads work in parallel. The edge decides once how many workers to start. The caller decides how the work is cut into
jobs (by file, by shard). Each worker keeps its own state between jobs. It is its own crate so that any change to how
jobs are handed out (the queue, the slot layout, the pool) lands in this crate alone, and so that lint, project and the
SDK share one port and one count type.

## 2. Scope

| In | Out |
|---|---|
| the port `SchedulerPort`: `run` (a set of jobs on the workers) and `on_owner` (a job on the pool's owner thread) | how jobs are cut (by file, by shard, by weight): the caller's |
| three adapters, each with its factory: rayon (a pool it builds), rayon over a pool the caller owns, sequential (the calling thread) | what a worker keeps between jobs: the worker's own closure |
| the use case `SpreadUseCase`: run a set of owned jobs through the port and answer in job order | reading the machine's core count: the edge reads it and passes it in |
| the use case `WorkersToStartUseCase`: how many workers to start from what was asked | timing jobs or reading a CPU clock: the profiling adapter's readings at this crate's points |
| `WorkerCount`, the one worker-count type every crate uses | the benchmark harness's thread-per-task port (benchmarks crate) and one language crate's private job port (languages): different contracts |
| test fakes behind the test-only `fixtures` feature | the thread-local lint session itself: inbound/lint's |

## 3. Definitions

| Term | Meaning |
|---|---|
| job | one unit of work, identified by its `JobNumber` (0 to count - 1) |
| set | all the jobs of one `run` call: one phase of a request |
| worker | a boxed closure `FnMut(JobNumber)`; one per active thread in a `run`; it is called once per job it takes |
| owner thread | thread 0 of the pool; `on_owner` always runs its job there |
| active count | the number of worker closures `spread` hands `run`: `min(workers, jobs)`, at least 1 |
| edge | the composition root (the SDK or the command line) that builds the port and the use cases |
| `Instruments` | the measuring adapter every constructor takes (domain/measure); `InstrumentsOff` in the product and gate images |
| point | a named place where the crate enters and leaves the measuring adapter (`scheduler.<name>`) |
| build 139 | the frozen perf baseline, commit 2a207464c |
| M19, M33, M37 | mechanisms kept from build 139 (mechanisms.md): `on_owner` on the owner thread; `spread`, `workers_to_start` and boxed jobs as one definition; cross-file work spread only for a large cohort |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| measure | rayon =1.12.0, thiserror =2.0.20; dhat =0.3.3 behind `fixtures` | inbound/lint (`SpreadUseCase`, `on_owner`), application/project (`SchedulerPort` and `WorkerCount`, through its cross-file `SpreadService`), edges/sdk, edges/cli (factories, `WorkersToStartUseCase`) | file (one job per file at most) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Runs a set of owned jobs through the scheduler and answers in job order; it exists so the "run these jobs, collect
/// answers in order" helper has one definition. Built once at the edge with the scheduler and the started worker count;
/// lint holds it.
pub trait SpreadUseCase: Send + Sync {
    /// Runs `work` once per job, handing `run` min(workers, jobs) closures (at least 1), and answers the values in job
    /// order. Fails with `SchedulerError` when the port refuses; panics above `u32::MAX` jobs. Called once per set.
    fn spread<J: Send, T: Send>(&self, jobs: Vec<J>, work: impl Fn(J) -> T + Sync)
        -> Result<Spread<T>, SchedulerError>;
}
/// What `spread` answers: a named wrapper so no public signature returns a bare tuple.
pub struct Spread<T> {
    /// One answer per job, in job order.
    pub values: Vec<T>,
}

/// Decides how many workers to start; it exists so pool sizing has one home and one count type.
pub trait WorkersToStartUseCase: Send + Sync {
    /// Answers the machine's count when 0 is asked, else the smaller of the asked and the machine's. Never fails.
    /// Called once per run, at the edge.
    fn workers_to_start(&self, asked: WorkersAsked) -> WorkerCount;
}
/// The worker count a caller asked for (0 = as many as the machine has).
pub struct WorkersAsked(pub usize);
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// Runs numbered jobs on workers; built once by an edge and held by lint, project and the SDK as
/// `Arc<dyn SchedulerPort>`, so one place spreads work.
pub trait SchedulerPort: Send + Sync + Debug {
    /// Calls each worker closure once per job it takes, each worker on one thread for the whole run; returns when every
    /// job ran. Fails with `NoWorkers` on an empty worker slice, `Unavailable` when the pool could not be built.
    /// Called once per set (a phase of a request).
    fn run(&self, workers: &mut [Box<dyn FnMut(JobNumber) + Send + '_>], count: JobCount)
        -> Result<(), SchedulerError>;
    /// Runs `job` on the pool's owner thread (thread 0), the same thread every call, so lint reaches its thread-local
    /// session. Fails with `Unavailable` and never calls the job when the pool could not be built. No default body.
    fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError>;
}
/// How many jobs a set holds.
pub struct JobCount(pub u32);
/// One job's number, 0 to count - 1, handed to the worker that runs it.
pub struct JobNumber(pub u32);
/// The one worker-count type every crate uses; given once to a factory or a use case.
pub struct WorkerCount(pub u32);
/// Why a set of jobs could not run.
pub enum SchedulerError {
    /// The pool could not be built or is gone; carries the reason.
    Unavailable {
        /// What failed, for the caller's error report.
        reason: SchedulerFailure,
    },
    /// No worker closure was given.
    NoWorkers,
}
/// The text of a scheduler failure, named so no public field is a bare string.
pub struct SchedulerFailure(pub Box<str>);
```

### 5.3 Factories (how an edge builds it)

```rust
/// The spread use case over the edge's one scheduler, generic over the measuring adapter it keeps for its point
/// (`Instruments` is not object-safe); `impl<I: Instruments> SpreadUseCase for SpreadUseCaseImpl<I>`.
impl<I: Instruments> SpreadUseCaseImpl<I> {
    /// Takes the scheduler, the started worker count and the measuring adapter; never fails.
    pub fn new(scheduler: Arc<dyn SchedulerPort>, workers: WorkerCount, instruments: I) -> Self;
}
/// The sizing use case, generic over the measuring adapter it keeps;
/// `impl<I: Instruments> WorkersToStartUseCase for WorkersToStartUseCaseImpl<I>`.
impl<I: Instruments> WorkersToStartUseCaseImpl<I> {
    /// Takes the machine's worker count (the edge reads the machine, so the crate does no I/O) and the measuring
    /// adapter; never fails.
    pub fn new(machine: WorkerCount, instruments: I) -> Self;
}
/// Builds a rayon pool of `workers` threads; the edge's default scheduler.
pub fn rayon<I: Instruments>(workers: WorkerCount, instruments: I) -> impl SchedulerPort;
/// Runs jobs on a pool the caller owns (the benchmark harness's, Tastemaker's); never builds or copies the pool.
pub fn rayon_over<P: AsRef<ThreadPool> + Send + Sync + 'static, I: Instruments>(pool: P, instruments: I)
    -> impl SchedulerPort;
/// Runs every job in order on the calling thread; the designed one-thread adapter, used by tests and the bench.
pub fn sequential<I: Instruments>(instruments: I) -> impl SchedulerPort;
/// Behind `fixtures`: runs every job on its one worker, for other crates' tests.
pub struct SchedulerFake;
/// Behind `fixtures`: answers `Unavailable`, for other crates' refusal tests.
pub struct FailingSchedulerFake;
/// Behind `fixtures`: counts the heap blocks each job allocates, so callers can prove no per-job allocation. Its
/// `run` reads dhat's heap stats, so it runs only under a running dhat profiler.
pub struct CountingSchedulerFake {
    /// The heap blocks each job of the last run allocated, one per job, in the order the jobs ran.
    pub blocks: Mutex<Vec<HeapBlocks>>,
}
/// Behind `fixtures`: heap blocks one job allocated, named so the count is not a job count or a bare integer.
pub struct HeapBlocks(pub u64);
```

### 5.4 Key types

```rust
/// The crate's measuring points; each converts to its stable name (`scheduler.<name>`).
pub enum SchedulerPoint {
    /// `scheduler.spread`: one `spread` call.
    Spread,
    /// `scheduler.run`: one `run` call.
    Run,
    /// `scheduler.job`: one job, on the thread that ran it; the per-step point.
    Job,
    /// `scheduler.on_owner`: one `on_owner` call.
    OnOwner,
    /// `scheduler.workers_to_start`: one sizing call.
    WorkersToStart,
}
/// Turns a point into the name the measuring adapter records.
impl From<SchedulerPoint> for PointName;
```

Not public: the three adapters (`pub(crate)`), the contract cases (`CASES`, `check`, test-only), and any
`impl SchedulerPort for Arc<P>` (a holder calls through `Arc<dyn SchedulerPort>` by deref). Jobs are boxed closures so
the SDK can hold one scheduler without a type parameter; that costs one indirect call per job.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SCHEDULER-1 | `run` MUST run every job exactly once and MUST NOT run more jobs at once than there are workers. | test `every_job_runs_once` (contract, every adapter and fake) |
| REQ-SCHEDULER-2 | Within one `run`, a worker MUST stay on one thread for every job it takes. | test `a_worker_stays_on_one_thread_for_the_whole_run` |
| REQ-SCHEDULER-3 | The caller MUST drop the worker closures on its own thread after `run` returns; state bound to a thread MUST be made and dropped inside one job. | test `the_closures_are_dropped_on_the_callers_thread` |
| REQ-SCHEDULER-4 | A `run` called from inside a job of another `run`, or from inside `on_owner`, MUST finish with every job run once and no deadlock. | tests `run_from_inside_on_owner_runs_every_job_once_over_{one,two,ten}_workers`, `run_from_inside_a_run_job_runs_every_job_once` |
| REQ-SCHEDULER-5 | The port MUST NOT take or give a setting; the worker count goes to the factory once. | listing check (built API equals api.txt); Tastemaker `port-takes-no-settings`, scenario `scheduler-tells-its-worker-count` |
| REQ-SCHEDULER-6 | No engine crate other than this one MUST spread a request's jobs over a pool or name rayon. The languages' private job port (decision 5) runs on the caller's pool, and the corpus's `ignore` walk runs the walker's own threads; neither is an engine crate spreading jobs. | Tastemaker `one-place-spreads-jobs` (its globs exclude the languages); the integrator's `git grep` over the manifests |
| REQ-SCHEDULER-7 | Every `on_owner` call on one scheduler MUST run on the same thread (pool thread 0), and a `run` from inside it MUST finish. | tests `on_owner_lands_on_one_thread_every_call` and the three nested-run rows |
| REQ-SCHEDULER-8 | A panic in a job MUST reach the caller of `run`, `on_owner` or `spread` once the set ends, as build 139's `par_iter` does. | test `a_panicking_job_reaches_the_caller` |

## 7. Behaviour

```gherkin
Feature: run a set of jobs on the workers

  Scenario: every job runs once
    Given a scheduler built by rayon(WorkerCount(2))
    When run is called with 8 jobs and 2 worker closures
    Then each job number 0 to 7 runs exactly once
    And no more than 2 jobs run at the same time

  Scenario: an empty set
    Given any adapter
    When run is called with JobCount(0)
    Then no worker is called and none runs after run returns

  Scenario: a worker keeps its thread
    Given any adapter
    When each worker records its thread id on every job of one run
    Then every worker saw exactly one thread id

  Scenario: the closures are dropped by the caller
    Given worker closures that each hold a value recording the thread that drops it
    When run returns
    Then every value was dropped on the caller's thread

  Scenario: no workers given
    Given any adapter
    When run is called with an empty worker slice
    Then it answers SchedulerError::NoWorkers

  Scenario: the pool could not be built
    Given a rayon adapter whose pool failed to build
    When run or on_owner is called
    Then it answers SchedulerError::Unavailable with a SchedulerFailure reason
    And the job is never called

Feature: the owner thread

  Scenario: on_owner lands on one thread
    Given a scheduler with 2 or more workers
    When on_owner is called from the test thread and again from inside a run job
    Then both calls record the same thread id

  Scenario: a run nested inside on_owner
    Given a scheduler with 1, 2 or 10 workers
    When run of 100 jobs is called from inside on_owner on the same scheduler
    Then all 100 jobs run once and control returns to the owner thread

  Scenario: a run nested inside a run job
    Given a scheduler with 1, 2 or 10 workers
    When run of 100 jobs is called from inside a job of another run on the same scheduler
    Then all 100 inner jobs run once and the outer run finishes

  Scenario: a panicking job
    Given any adapter
    When one job of a run panics
    Then the panic reaches the caller of run once the set ends

Feature: spread a set of owned jobs

  Scenario: one port call, answers in order
    Given SpreadUseCaseImpl::new over a recording fake port
    When spread is called with a set of jobs
    Then the port sees exactly one run call
    And the values come back in job order

  Scenario: the active worker count
    Given SpreadUseCaseImpl::new with 10 workers
    When spread is called with 3 jobs
    Then run is handed 3 closures
    And with 2 workers over 8 jobs it is handed 2, and with 4 workers over 0 jobs it is handed 1

  Scenario: the port refuses
    Given SpreadUseCaseImpl::new over FailingSchedulerFake
    When spread is called
    Then it answers SchedulerError::Unavailable and does not panic

  Scenario: allocations do not grow with the job count
    Given dhat counting allocations
    When spread runs 10 jobs and then 1,000 jobs
    Then the two counts differ only by the slot and answer vectors

Feature: workers to start

  Scenario Outline: sizing from what was asked
    Given WorkersToStartUseCaseImpl::new(WorkerCount(<machine>))
    When workers_to_start(WorkersAsked(<asked>)) is called
    Then it answers WorkerCount(<started>)

    Examples:
      | machine | asked | started |
      | 8       | 0     | 8       |
      | 8       | 3     | 3       |
      | 8       | 20    | 8       |

Feature: measuring points

  Scenario: every point entered and left
    Given every adapter and use case built with RecordingInstruments
    When the crate's fixture work runs
    Then scheduler.run is entered once per run, scheduler.job once per job on the thread that ran it,
      scheduler.on_owner once per call, and every enter is left

  Scenario: zero cost off
    Given every constructor handed InstrumentsOff
    When the contract runs
    Then every contract row still passes
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf-gains row 54: per-worker memory budget (`PoolBudget::for_workers`), ten workers, peak down 7 to 10% (fastapi 997 to 933 MiB, dagster 3,140 to 2,829 MiB) | `SpreadUseCaseImpl::spread` hands `run` `workers.clamp(1, count.max(1))` closures, so the divisor is the set's active count; the share is made and dropped inside each job | `WorkerCount` given once (`rayon(WorkerCount)`, `SpreadUseCaseImpl::new`); the port takes no settings |
| perf-gains row 13: many workers sharing a frozen prepared set (built in programs, symbols and screen in the lift step after the move, owner D7, BUILD.md) | `run`'s closures borrow (`+ '_`), so jobs need not be owned or `'static` | `run(&self, &mut [Box<dyn FnMut(JobNumber) + Send + '_>], JobCount)` |

| Mechanism it must not change | Why |
|---|---|
| M19: `on_owner` runs on the pool's owner thread (thread 0 directly when already there, `install` on a one-thread pool, `broadcast` to worker 0 otherwise) | lint reaches its thread-local session there, as build 139 does |
| M33: `spread` (lint's ordered collect), `workers_to_start` and boxed jobs, each with one definition | build 139's `jobs::run`; routing every job set through the port measured within noise (one worker 21.79 to 21.71 s CPU, ten workers 32.24 to 31.95 s, wall 12.13 to 11.78 s) |
| M37: cross-file work spread only for a large cohort | project's rule, unchanged |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_scheduler` (Callgrind exclusive Ir) and the program total | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less |
| allocator calls | same five workloads | +0.5% or less |
| landing-gate line for `scheduler.job` (per job, at most per file) | fastapi, dagster | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff |
| ten-worker wall: dagster 4,385.3 ms (NF 1.15%), Django 1,898.9 (1.90%), pandas 2,141.9 (2.58%), fastapi 807.1 (3.95%), hono 189.6 (5.32%), vite 328.7 (10.55%), ripgrep 117.7 (8.84%), clap 129.2 (16.36%) | build 139 median, re-measured in the same window | `median(new) <= median(build 139) x (1 + NF)` |
| ten-worker heap high water: dagster 1,492.5 MiB (0.19%), Django 1,411.6 (1.18%), pandas 1,337.6 (0.07%), fastapi 704.8 (0.52%), hono 305.9 (1.98%), vite 330.8 (1.24%), ripgrep 285.4 (1.50%), clap 249.5 (0.20%) | same | same rule |
| test-only symbols in the release images | 0 | 0 `CountingSchedulerFake` symbols |

The crate has no improvement target of its own: the port must not cost.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::rayon` | `WorkerCount` (once), `I: Instruments` | edges/sdk, edges/cli |
| `factory::rayon_over` | `P: AsRef<ThreadPool> + Send + Sync + 'static` (a pool the caller owns), `I: Instruments` | Tastemaker's composition and the benchmark harness (tools/benchmark), handed to the SDK through `WorkerPool::over` |
| `factory::sequential` | `I: Instruments` | tests, the crate's bench |
| `SpreadUseCaseImpl::new` | `Arc<dyn SchedulerPort>`, `WorkerCount` (started), `I: Instruments` | edges/sdk, edges/cli (handed to lint) |
| `WorkersToStartUseCaseImpl::new` | `WorkerCount` (the machine's), `I: Instruments` | edges/sdk, edges/cli |

`I` is generic, never `dyn`. The port is held as `Arc<dyn SchedulerPort>` and crossed once per set.

| Never builds or reaches for itself | Handed in instead |
|---|---|
| the machine's core count (no I/O) | `WorkerCount` through `WorkersToStartUseCaseImpl::new` |
| a clock or CPU timer | the profiling adapter's reading at `scheduler.job` (`worker_cpu`, measuring images only) |
| a measuring adapter, `ryo_profile` | `I: Instruments` through every constructor |
| a pool other than the one its factory builds or is handed | the pool through `rayon_over` |
| a store, another crate's service, a global or static, a thread-local session | none needed |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `SchedulerFake.fails: bool` (flag F12) | two fakes: `SchedulerFake` and `FailingSchedulerFake` |
| `on_owner`'s default body (one `run` of one job) | no default: every adapter and fake answers it |
| `jobs::run` reaching rayon directly in the executor | `SpreadUseCase` over the port |
| `jobs::run`'s private CPU timer | none in the crate; the profiling adapter at `scheduler.job` |
| `MachineWorkers` and `StartedWorkers` passed per call | the machine's `WorkerCount` given once at `new`; `WorkersAsked` stays the one argument of `workers_to_start` |
| `RAYON_NUM_THREADS` | read by no crate code; the edge passes the started `WorkerCount`. As at build 139, `rayon(WorkerCount(0))` builds `num_threads(0)`, which rayon itself sizes from `RAYON_NUM_THREADS` or the cores |

The only cargo feature is the test-only `fixtures` (`dep:dhat`).

| Measuring point | Where | Rows in / out |
|---|---|---|
| `scheduler.spread` (`Spread`) | `SpreadUseCaseImpl::spread`, around the one `run` | no |
| `scheduler.run` (`Run`) | each adapter's `run` | yes: jobs in (`JobCount`), workers used out |
| `scheduler.job` (`Job`), per step | each adapter, around one job, on the job's own thread | no |
| `scheduler.on_owner` (`OnOwner`) | each adapter's `on_owner` | no |
| `scheduler.workers_to_start` (`WorkersToStart`) | `WorkersToStartUseCaseImpl::workers_to_start` | yes: workers started out |

Build 139's clocks: every job runs inside one `scheduler.job` entered by the adapter on the job's thread, while the
calling thread holds `scheduler.spread` or `scheduler.run` open (`jobs.rs:11-15`'s owner).

Outcomes, each a `pub(crate) const` in `src/outbound/scheduler/constants.rs` beside `SchedulerPoint`, at
`scheduler.run`, `scheduler.on_owner` and `scheduler.spread`: `ran`, `no_workers`, `unavailable`.

Places with deliberately no point: `spread` putting one answer in its slot in job order (per element); `run`'s atomic
fetch of the next job number (per element). Both are measured out of process, by crate.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | `on_owner` (the SDK's owner-thread method) | kept, with no default body: lint reaches its thread-local session on the pool's owner thread, as build 139 does (inbound/lint decision 4) | Settled | owner: "take what we already learned and just put it into a sensible architecture" (M19) |
| 2 | where the "run these jobs, collect answers in order" helper lives | here, public, as the use case `SpreadUseCase`; scheduler and worker count given once at `new` | Accepted | one definition of lint's ordered collect instead of three; a change to how lint's sets are handed out lands here alone (project's cross-file `SpreadService` shards over `run` itself) |
| 3 | pool sizing (`workers_to_start`), today in `values` | moves here as `WorkersToStartUseCase`; `MachineWorkers` and `StartedWorkers` fold into `WorkerCount`; the machine's count given at `new` | Accepted | `values` dissolves; three newtypes for one count become one |
| 4 | boxed closures or a generic `run` | jobs stay boxed closures | Accepted | a generic `run` stops the SDK holding one scheduler without a type parameter; the cost measured within noise |
| 5 | the two other "run these jobs" contracts (the benchmark harness's thread per task; one language crate's private port) | both stay where they are, carried by the benchmarks and languages sheets | Accepted | different contracts: a thread per task cannot be a bounded pool, and a language may import only `language` |
| 6 | same-layer imports (outbound importing outbound) | allowed when there is no loop, written into the plan; the store itself now imports only table and measure (store decision 5) | Accepted | the scheduler imports nothing outbound, so no loop can form |
| 7 | how the SDK names the scheduler it holds | `Arc<dyn SchedulerPort>`, called by deref; no blanket `impl SchedulerPort for Arc<P>`; `SpreadUseCaseImpl::new` takes the `Arc` | Accepted | the factories return an unnameable `impl SchedulerPort`; one indirect call per set; adapters stay private |
| 8 | how the moved `jobs::run` body and the `on_owner` override meet the workspace lints (`as_conversions`, `expect_used`, `indexing_slicing`, `panic`) | the index through `usize::try_from` and `.get(..)`; every lock `.lock().unwrap_or_else(PoisonError::into_inner)`; the port's refusal answered with `?`; the three panics of `jobs::run` (over `u32::MAX` jobs, a job taken twice, a job that did not run) kept as `assert!`s under `# Panics`; the owner thread id goes with the CPU timing | Made | the code's way, written to the lints as they stand: the same answers and panics (d2502dca4 jobs.rs:26, :34, :41; 2a207464c adapter.rs:61, where only worker 0 locks the mutex) |
| 9 | the type of `CountingSchedulerFake.blocks` | `Mutex<Vec<HeapBlocks>>`, `HeapBlocks(pub u64)` behind `fixtures`, one per job of the last run | Made | one definition per concept: a heap-block count is not a `JobCount`; main's `u64` per job (fake.rs:40-41) named |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| the rayon adapter's thread-per-worker property is read from the code and rayon-core 1.13.0 (`registry.rs:496-563`), and tested only for the case inside the pool | builder (contract rows) | the outside-any-pool and cross-pool cases have no test |
| `CountingSchedulerFake`'s one caller outside this crate is the SDK's `worker_pool_over_a_callers_scheduler_runs_on_it`, whose `run` reads dhat's heap stats and so needs a running dhat profiler | edges/sdk (requests/scheduler.md) | kept as main's designed proof; the SDK row runs it under `dhat::Profiler::builder().testing().build()` or uses `SchedulerFake` |
| where the case harness `cases::Case` lives for this crate's private contract rows | builder | copied per crate (moves.tsv) |
| 753bddbb90's perf effect (thread spawns per shard against the pool) | none | never measured; no record found |
| the SDK's public `From<Arc<rayon::ThreadPool>> for WorkerPool` puts rayon on the SDK's surface | edges/sdk sheet | not this crate's |
| whether a per-job enter and leave on `InstrumentsOff` is free inside the rayon closure | integrator | the landing-gate line for `scheduler.job` measures it |
