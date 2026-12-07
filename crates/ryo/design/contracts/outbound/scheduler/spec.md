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
| private test doubles and local tests of scheduler behavior | the thread-local lint session itself: inbound/lint's |

## 3. Definitions

| Term | Meaning |
|---|---|
| job | one unit of work, identified by its `JobNumber` (0 to count - 1) |
| set | all the jobs of one `run` call: one phase of a request |
| worker | a boxed closure `FnMut(JobNumber)`; one supplied slot that runs once per claimed job and can remain idle |
| owner thread | pooled adapters use worker zero; inline adapters use the invoking thread |
| active count | the number of worker closures `spread` hands `run`: `min(workers, jobs)`, at least 1 |
| edge | the composition root (the SDK or the command line) that builds the port and the use cases |
| `Instruments` | the measuring adapter every constructor takes (domain/measure); `InstrumentsOff` in the product and gate images |
| point | a named place where the crate enters and leaves the measuring adapter (`scheduler.<name>`) |
| build 139 | the frozen perf baseline, commit 2a207464c |
| M19, M33, M37 | mechanisms kept from build 139 (mechanisms.md): `on_owner` on the owner thread; `spread`, `workers_to_start` and boxed jobs as one definition; cross-file work spread only for a large cohort |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| measure | rayon =1.12.0, thiserror =2.0.20; dhat =0.3.3 and divan for development | inbound/lint (`SpreadUseCase`, `on_owner`), application/project (`SchedulerPort` and `WorkerCount`, through its cross-file `SpreadService`), edges/sdk, edges/cli (factories, `WorkersToStartUseCase`) | once per set; one callback per shard or chunk |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Runs a set of owned jobs through the scheduler and answers in job order; it exists so the "run these jobs, collect
/// answers in order" helper has one definition. Built once at the edge with the scheduler and the started worker count;
/// lint holds it.
pub trait SpreadUseCase: Send + Sync {
    /// Runs `work` once per job, handing `run` min(workers, jobs) closures (at least 1), and answers the values in job
    /// order. Called once per set.
    /// # Panics
    /// Panics with "the scheduler runs the jobs" and the port error on refusal.
    /// Also unwinds on callback panic, unrepresentable count, duplicate take or missing result.
    fn spread<J: Send, T: Send>(&self, jobs: Vec<J>, work: impl Fn(J) -> T + Sync)
        -> Spread<T>;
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
pub struct WorkersAsked { /* private count */ }
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// Runs numbered jobs on workers; built once by an edge and held by lint, project and the SDK as
/// `Arc<dyn SchedulerPort>`, so one place spreads work.
pub trait SchedulerPort: Send + Sync + Debug {
    /// Calls each worker closure once per job it takes, each worker on one thread for the whole run; returns when every
    /// job ran. Real adapters fail with `NoWorkers` on an empty worker slice, `Unavailable` when the pool could not be built.
    /// Called once per set (a phase of a request).
    /// # Errors
    /// Empty worker slices or pool build failure, in that order for real adapters.
    /// # Panics
    /// Propagates callback panics after the scope joins.
    fn run(&self, workers: &mut [Box<dyn FnMut(JobNumber) + Send + '_>], count: JobCount)
        -> Result<(), SchedulerError>;
    /// Pooled adapters use worker zero; sequential and successful fakes call inline. TLS-affine lint uses a pool
    /// or the single replay caller. Fails with `Unavailable` and never calls the job when the pool could not be built. No default body.
    /// # Errors
    /// Returns the stored pool failure.
    /// # Panics
    /// Propagates the callback panic.
    fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError>;
}
/// How many jobs a set holds.
pub struct JobCount { /* private count */ }
/// One job's number, 0 to count - 1, handed to the worker that runs it.
pub struct JobNumber { /* private count */ }
/// The one worker-count type every crate uses; given once to a factory or a use case.
pub struct WorkerCount { /* private count */ }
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
pub struct SchedulerFailure(
    /// The original build error, displayed verbatim for lint.
    String,
);
```

SchedulerFailure converts from and into String. Unavailable displays `cannot start workers: {reason}`. NoWorkers
displays `no worker was given to run the jobs on`.
The failing fake supplies `the fake was told to fail`. Empty workers take precedence over a failed real pool.
Only FailingSchedulerFake always returns its scripted refusal. Each count supports From in both directions.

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
/// Runs jobs on a pool the caller owns (the SDK supplies its single pool); never builds or copies the pool.
pub fn rayon_over<P: AsRef<ThreadPool> + Send + Sync + 'static, I: Instruments>(pool: P, instruments: I)
    -> impl SchedulerPort;
/// Runs every job in order on the calling thread; the designed one-thread adapter, used by tests and the bench.
pub fn sequential<I: Instruments>(instruments: I) -> impl SchedulerPort;
```

### 5.4 Key types

```rust
/// The crate's measuring points; each converts to its stable name (`scheduler.<name>`).
pub(crate) enum SchedulerPoint {
    /// `scheduler.spread`: one `spread` call.
    Spread,
    /// `scheduler.run`: one `run` call.
    Run,
    /// `scheduler.job`: one job, on the thread that ran it; the per-step point.
    Job,
    /// `scheduler.on_owner`: one `on_owner` call.
    OnOwner,
    /// `scheduler.off_owner_job`: a callback executing off this run’s invoking thread.
    OffOwnerJob,
    /// `scheduler.workers_to_start`: one sizing call.
    WorkersToStart,
}
/// Turns a point into the name the measuring adapter records.
impl From<SchedulerPoint> for PointName;
```

Not public: the three adapters (`pub(crate)`), the contract case data, the test doubles, and any
`impl SchedulerPort for Arc<P>` (a holder calls through `Arc<dyn SchedulerPort>` by deref). Jobs are boxed closures so
the SDK can hold one scheduler without a type parameter; that costs one indirect call per job.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-SCHEDULER-1 | With supplied workers, a successful `run` MUST run every job exactly once and MUST NOT run more jobs at once than there are workers. | test `every_job_runs_once` (unmetered success contract on real adapters and SchedulerFake; counting fake has focused dhat cases) |
| REQ-SCHEDULER-2 | Within one `run`, a worker MUST stay on one thread for every job it takes. Its closure may borrow the call’s shared prepared set. | test `a_worker_stays_on_one_thread_for_the_whole_run`; borrowed-work fit probe |
| REQ-SCHEDULER-3 | The caller MUST drop the worker closures on its own thread after `run` returns; state bound to a thread MUST be made and dropped inside one job. | test `the_closures_are_dropped_on_the_callers_thread` |
| REQ-SCHEDULER-4 | A `run` called from inside a job of another `run`, or from inside `on_owner`, MUST finish with every job run once and no deadlock. | tests `run_from_inside_on_owner_runs_every_job_once_over_{one,two,ten}_workers`, `run_from_inside_a_run_job_runs_every_job_once` |
| REQ-SCHEDULER-5 | The port MUST NOT take or give a setting; the worker count goes to the factory once. | listing check (built API equals api.txt); Tastemaker `port-takes-no-settings`, scenario `scheduler-tells-its-worker-count` |
| REQ-SCHEDULER-6 | No engine crate other than this one MUST spread a request's jobs over a pool or name rayon. The languages' private job port (decision 5) runs on the caller's pool, and the corpus's `ignore` walk runs the walker's own threads; neither is an engine crate spreading jobs. | Tastemaker `one-place-spreads-jobs` (its globs exclude the languages); the integrator's `git grep` over the manifests |
| REQ-SCHEDULER-7 | Pooled `on_owner` calls MUST use worker zero of the exact owned or supplied pool; inline `on_owner` calls MUST use their caller. A nested run MUST finish. | tests `on_owner_lands_on_one_thread_every_call` and the three nested-run rows |
| REQ-SCHEDULER-8 | A panic in a job MUST reach the caller of `run`, `on_owner` or `spread` once the set ends, as build 139's `par_iter` does. Spread MUST panic when run refuses the set (jobs.rs:35). | tests `a_panicking_job_reaches_the_caller`, `spread_panics_when_the_port_refuses` |

## 7. Behaviour

```gherkin
Feature: run a set of jobs on the workers

  Scenario: every job runs once
    Given a scheduler built by rayon(WorkerCount::from(2_u32), kit)
    When run is called with 8 jobs and 2 worker closures
    Then each job number 0 to 7 runs exactly once
    And no more than 2 jobs run at the same time

  Scenario: an empty set
    Given a successful adapter with nonempty workers
    When run is called with JobCount::from(0_u32)
    Then no worker is called and none runs after run returns

  Scenario: a worker keeps its thread
    Given any adapter
    When each worker records its thread id on every job of one run
    Then each closure records at most one distinct thread, including idle closures
    And each submitted ID runs once with surplus closures and with zero jobs

  Scenario: the closures are dropped by the caller
    Given worker closures that each hold a value recording the thread that drops it
    When run returns
    Then every captured value is still alive
    When the caller drops its worker boxes
    Then every recorded destructor thread ID equals the caller's

  Scenario: no workers given
    Given a real adapter or SchedulerFake
    When run is called with an empty worker slice at any job count
    Then it answers SchedulerError::NoWorkers

  Scenario: the counting fixture replaces its measurements
    Given a CountingSchedulerFake with two recorded job deltas
    When on_owner runs one allocating callback inline
    Then its vector holds only that callback’s delta
    When run receives an empty worker slice
    Then it succeeds and clears the vector

  Scenario: the pool could not be built
    Given a rayon adapter whose pool failed to build
    When run with nonempty workers or on_owner is called
    Then it answers SchedulerError::Unavailable with a SchedulerFailure reason
    And the job is never called

Feature: the owner thread

  Scenario: on_owner lands on one thread
    Given a pooled scheduler
    When two distinct caller threads invoke on_owner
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
    Given a working scheduler
    When a callback panics through run, on_owner or spread
    Then the caller catches the unwind and can run another set with every measured span balanced

Feature: spread a set of owned jobs

  Scenario: one port call, answers in order
    Given SpreadUseCaseImpl::new(Arc::new(recording_port), workers, kit)
    When spread is called with a set of jobs
    Then the port sees exactly one run call
    And the values come back in job order

  Scenario: the active worker count
    Given SpreadUseCaseImpl::new(scheduler, WorkerCount::from(10_u32), kit)
    When spread is called with 3 jobs
    Then run is handed 3 closures
    And with 2 workers over 8 jobs it is handed 2, and with 4 workers over 0 jobs it is handed 1

  Scenario: the port refuses
    Given SpreadUseCaseImpl::new(Arc::new(FailingSchedulerFake), workers, kit)
    When spread is called
    Then spread panics with "the scheduler runs the jobs" and the port error

  Scenario: allocations do not grow with the job count
    Given the isolated dhat testing binary, fixed workers and both inputs already built
    When spread runs 10 jobs and then 40 jobs
    Then the total_blocks deltas around the two calls are equal

Feature: workers to start

  Scenario Outline: sizing from what was asked
    Given WorkersToStartUseCaseImpl::new(WorkerCount::from(<machine>), kit)
    When workers_to_start(WorkersAsked::from(<asked>)) is called
    Then it answers WorkerCount::from(<started>)

    Examples:
      | machine | asked | started |
      | 8       | 0     | 8       |
      | 8       | 3     | 3       |
      | 8       | 20    | 8       |

Feature: measuring points

  Scenario: every point entered and left
    Given every adapter and use case built with clones of a test-local Instruments event log
    When the crate's fixture work runs
    Then Run is entered once per run and Job once per callback on its executing thread
    And OffOwnerJob occurs only when the current run’s caller is on a different thread
    And OnOwner occurs once per call and every token is left, including refusal and unwind

  Scenario: zero cost off
    Given every constructor handed the test-local no-op Instruments
    When the contract runs
    Then the unmetered success cases pass on each real adapter
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf-gains row 54: per-worker memory budget (`PoolBudget::for_workers`), ten workers, peak down 7 to 10% (fastapi 997 to 933 MiB, dagster 3,140 to 2,829 MiB) | `SpreadUseCaseImpl::spread` hands `run` `workers.clamp(1, count.max(1))` closures, so the divisor is the set's active count; the share is made and dropped inside each job | `WorkerCount` given once (`rayon(workers, kit)`, `SpreadUseCaseImpl::new`); the port takes no settings |
| perf-gains row 13: many workers sharing a frozen prepared set (built in programs, symbols and screen from the first build, owner D7, BUILD.md) | `run`'s closures borrow (`+ '_`), so jobs need not be owned or `'static` | `run(&self, &mut [Box<dyn FnMut(JobNumber) + Send + '_>], JobCount)` |

| Mechanism it must not change | Why |
|---|---|
| M19: `on_owner` runs on the pool's owner thread (thread 0 directly when already there, `install` on a one-thread pool, `broadcast` to worker 0 otherwise) | lint reaches its thread-local session there, as build 139 does |
| M33: `spread` (lint's ordered collect), `workers_to_start` and boxed jobs, each with one definition | build 139's `jobs::run`; routing every job set through the port measured within noise (one worker 21.79 to 21.71 s CPU, ten workers 32.24 to 31.95 s, wall 12.13 to 11.78 s) |
| M37: cross-file work spread only for a large cohort | project's rule, unchanged |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_scheduler` (Callgrind exclusive Ir) and the program total | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | total +0.2% or less; exclusive +0.2% when the crate accounts for at least 1% of build 139 total Ir |
| allocator calls | same five workloads | +0.5% or less |
| landing-gate line for `scheduler.job` and `scheduler.off_owner_job` (per job, per file-shard, project-shard, admission or delivery chunk) | fastapi, dagster | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff |
| ten-worker wall: dagster 4,385.3 ms (NF 1.15%), Django 1,898.9 (1.90%), pandas 2,141.9 (2.58%), fastapi 807.1 (3.95%), hono 189.6 (5.32%), vite 328.7 (10.55%), ripgrep 117.7 (8.84%), clap 129.2 (16.36%) | build 139 median, re-measured in the same window | `median(new) <= median(build 139) x (1 + NF)` |
| ten-worker heap high water: dagster 1,492.5 MiB (0.19%), Django 1,411.6 (1.18%), pandas 1,337.6 (0.07%), fastapi 704.8 (0.52%), hono 305.9 (1.98%), vite 330.8 (1.24%), ripgrep 285.4 (1.50%), clap 249.5 (0.20%) | same | same rule |
| test-only symbols in the release images | 0 | 0 `CountingSchedulerFake` symbols |

Project maps a returned scheduling error to WorkersFailed. A callback panic unwinds.
Schedule every nonempty homogeneous shard even when jobs outnumber workers. Project receives the underlying scheduler
and its resolved closed-worker capacity. Job selection uses that capacity without inspecting the store.

For upgrades.md §4, lend all nonempty shards the shared set through the existing borrowing callback. Require 412
fastapi bindings at both one and six shards. At fixed affinity, the absolute median Ir difference divided by one-shard
median Ir must fit the fresh one-shard self-floor. Price ordinary G1 separately. Ten-worker prep targets 0.351 CPU-s.

The crate has no improvement target of its own: the port must not cost.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::rayon` | `WorkerCount` (once), `I: Instruments` | edges/sdk, edges/cli |
| `factory::rayon_over` | `P: AsRef<ThreadPool> + Send + Sync + 'static` (a pool the caller owns), `I: Instruments` | The benchmark calls WorkerPool::try_default(kit.clone()) once. The SDK builds the pool, reads its actual width and calls rayon_over. An external caller with a scheduler uses WorkerPool::over. |
| `factory::sequential` | `I: Instruments` | tests, the bench and current_thread replay on main |
| `SpreadUseCaseImpl::new` | `Arc<dyn SchedulerPort>`, `WorkerCount` (started), `I: Instruments` | edges/sdk, edges/cli (handed to lint) |
| `WorkersToStartUseCaseImpl::new` | `WorkerCount` (the machine's), `I: Instruments` | edges/sdk, edges/cli |

`I` is generic, never `dyn`. The port is held as `Arc<dyn SchedulerPort>` and crossed once per set.

| Never builds or reaches for itself | Handed in instead |
|---|---|
| the machine's core count (no I/O) | `WorkerCount` through `WorkersToStartUseCaseImpl::new` |
| a clock or CPU timer | the profiling adapter's reading at `scheduler.off_owner_job` (`worker_cpu`, measuring images only) |
| a measuring adapter, `ryo_profile` | `I: Instruments` through every constructor |
| a pool other than the one its factory builds or is handed | the pool through `rayon_over` |
| a store, another crate's service, a global or static, a thread-local session | none needed |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `SchedulerFake.fails: bool` (flag F12) | two fakes: `SchedulerFake` and `FailingSchedulerFake` |
| `on_owner`'s default body (one `run` of one job) | no default: every adapter and fake answers it |
| `jobs::run` reaching rayon directly in the executor | `SpreadUseCase` over the port |
| `jobs::run`'s private CPU timer | none in the crate; the profiling adapter at `scheduler.off_owner_job` |
| `MachineWorkers` and `StartedWorkers` passed per call | the machine's `WorkerCount` given once at `new`; `WorkersAsked` stays the one argument of `workers_to_start` |
| `RAYON_NUM_THREADS` | read by no crate code; the edge passes the started `WorkerCount`. As at build 139, `rayon(WorkerCount::from(0_u32), kit)` builds `num_threads(0)`, which rayon itself sizes from `RAYON_NUM_THREADS` or the cores |

The manifest declares no Cargo features.

| Measuring point | Where | Rows in / out |
|---|---|---|
| `scheduler.spread` (`Spread`) | `SpreadUseCaseImpl::spread`, around the one `run` | no |
| `scheduler.run` (`Run`) | each adapter's `run` | yes: jobs in (`JobCount`), all supplied closures out, including idle |
| `scheduler.job` (`Job`), per step | each adapter, around one job, on the job's own thread | no |
| `scheduler.off_owner_job` (`OffOwnerJob`) | around the callback only off this run’s caller | zero / zero |
| `scheduler.on_owner` (`OnOwner`) | each adapter's `on_owner` | no |
| `scheduler.workers_to_start` (`WorkersToStart`) | `WorkersToStartUseCaseImpl::workers_to_start` | yes: workers started out |

Each run captures its invoking thread ID. Every callback enters Job; only callbacks on another thread also enter
OffOwnerJob, relative to that run even when nested. Scoped guards leave on return, refusal and unwind in reverse order.
Spread and both job points leave zero rows. Run records submitted jobs and supplied closures, including idle closures.

Outcomes, each a `pub(crate) const` in `src/outbound/scheduler/constants.rs` beside `SchedulerPoint`, used by name
at each emission at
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
| 6 | same-layer imports (outbound importing outbound) | allowed when there is no loop, written into the plan; the edge supplies WorkerCount and the table factory receives ryo_table::WorkerShare; store imports only table and measure (store decision 6) | Accepted | the scheduler imports nothing outbound, so no loop can form |
| 7 | how the SDK names the scheduler it holds | `Arc<dyn SchedulerPort>`, called by deref; no blanket `impl SchedulerPort for Arc<P>`; `SpreadUseCaseImpl::new` takes the `Arc` | Accepted | the factories return an unnameable `impl SchedulerPort`; one indirect call per set; adapters stay private |
| 8 | spread refusal and unwind | Spread returns ordered values. A port refusal panics with “the scheduler runs the jobs” and the error. Callback panics unwind. | Made | Reading of d2502dca4 jobs.rs:8-11,33-35. The direct port caller receives SchedulerError. |
| 9 | the type of `CountingSchedulerFake.blocks` | `Mutex<Vec<HeapBlocks>>`, `HeapBlocks(u64)` in private test code, one per job of the last run | Made | one definition per concept: a heap-block count is not a `JobCount`; main's `u64` per job (fake.rs:40-41) named |
| 10 | queue exhaustion | Use relaxed fetch_add when count plus all terminal claimant increments fits u32; otherwise use bounded claims stopping at count. | Made | Reading of the measured relaxed loop at f4ae3bd802 rayon/adapter.rs:66 and the boundary in P2.68. |
| 11 | self-contained tests | Tests exercise scheduler directly with local Instruments mocks. The crate exports no test code. | Accepted | D8, owner: “we should just assume that contract is correct and we're just running that crate”. |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| shared-set coverage (upgrades.md section 4.6) | integration gate | TypeScript and Rust lack prototype measurements; hold their ten-worker cells to build 139. Cross-file rules beyond the prototype project tables remain unverified. |
| the rayon adapter's thread-per-worker property is read from the code and rayon-core 1.13.0 (`registry.rs:496-563`), and tested inside and outside the pool | builder (contract rows) | cross-pool waiting is read from Rayon |
| 753bddbb90's perf effect (thread spawns per shard against the pool) | none | never measured; no record found |
| the SDK's public `From<Arc<rayon::ThreadPool>> for WorkerPool` puts rayon on the SDK's surface | edges/sdk sheet | not this crate's |
| whether a per-job enter and leave on `InstrumentsOff` is free inside the rayon closure | integrator | the landing-gate line for `scheduler.job` and `scheduler.off_owner_job` measures it |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Nu-hex layout](../../PATTERN.md#63-directories)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
