# outbound/scheduler

The evidence for the scheduler's contract: what main (f4ae3bd802) and the perf branch (2a207464c, build 139) hold, what
the draft keeps, and why. spec.md states the contract; this sheet carries the quotes behind it.

Revisions: MAIN = f4ae3bd802, TIP = 2a207464c, parked port branch = d2502dca4 (one commit off the tip,
`claude/wayback-u1-scheduler-port`). All reads are `git -C /workspaces/idiomatic-public-benchmark show`.

## 1. Owns

Running a set of numbered jobs on workers. One thing. The worker count is decided once at the edge and handed to the
factory; how jobs are cut (by file, by shard, by weight) is the caller's; what a worker keeps between jobs is the
worker's own closure.

## 2. On main (f4ae3bd802)

**Where.** `crates/ryo/crates/core/src/outbound/scheduler/`: 207 Rust lines without tests and fixtures
(interface 20, types 14, errors 15, factory 27, adapters 4, rayon 6 + 90, sequential 6 + 25), plus 144 lines of
fixtures behind the `fixtures` feature (contract 73, fake 67, mod 4).

**The contract, verbatim.**

```text
/// Main's port: runs numbered jobs on workers; the draft keeps it verbatim so one place spreads work.
pub trait SchedulerPort: Send + Sync + std::fmt::Debug {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:8
workers: &mut [Box<dyn FnMut(JobNumber) + Send + '_>],  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:17
count: JobCount,  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:18
) -> Result<(), SchedulerError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:19
/// Main's job count: how many jobs one `run` holds; kept as the draft's count type.
pub struct JobCount(pub u32);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/types.rs:6
/// Main's job number: tells a worker which job it is running; kept unchanged.
pub struct JobNumber(pub u32);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/types.rs:10
/// Main's worker count: given once to a factory; the draft makes it the one count type every crate uses.
pub struct WorkerCount(pub u32);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/types.rs:14
/// Main's error for a set that cannot run; the draft keeps it and names the failure reason `SchedulerFailure`.
pub enum SchedulerError {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/errors.rs:5
Unavailable {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/errors.rs:8
NoWorkers,  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/errors.rs:14
/// Main's factory for an owned rayon pool of `workers` threads; the edge's default scheduler.
pub fn rayon(workers: WorkerCount) -> impl crate::outbound::scheduler::interface::SchedulerPort {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/factory.rs:11
/// Main's factory over a pool the caller owns; SDK composition hands its pool through it.
pub fn rayon_over<P: AsRef<rayon::ThreadPool> + Send + Sync + 'static>(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/factory.rs:17
/// Main's one-thread factory, deleted on the tip; the draft restores it for the bench and tests.
pub fn sequential() -> impl crate::outbound::scheduler::interface::SchedulerPort {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/factory.rs:25
```

The doc of `run`: "A worker is called by one thread at a time and keeps what it owns between jobs." Each worker is
its own boxed closure, so per-worker state is owned by that closure and no job takes a lock. But the closures are
dropped by the caller, on the caller's thread, after `run` returns: state bound to a thread (a pool share, pooled
tables) cannot live in a closure across jobs (section 5).

**Public items: 9** (`SchedulerPort`, `run`, `JobCount`, `JobNumber`, `WorkerCount`, `SchedulerError`, `rayon`,
`rayon_over`, `sequential`), plus 4 behind `fixtures` (`contract::CASES`, `contract::check`, `fake::SchedulerFake`,
`fake::CountingSchedulerFake`).

**Who implements it.** `SchedulerRayonAdapter` (every worker drains one atomic queue inside a `pool.scope`):

```text
/// Main's rayon adapter: each worker drains one atomic queue inside a `pool.scope`; the draft's adapter body.
pub(crate) struct SchedulerRayonAdapter {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:22
pool.scope(|scope| {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:61
let job = next.fetch_add(1, Ordering::Relaxed);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:66
/// Main's in-order adapter on the calling thread; restored with its two tests.
pub(crate) struct SchedulerSequentialAdapter;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/adapters/sequential/adapter.rs:9
/// Main's fake that runs every job on one worker; other crates' tests stand the port in with it.
pub struct SchedulerFake {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/fixtures/fake.rs:11
/// Main's fake that counts heap blocks per job; proves callers allocate nothing per job.
pub struct CountingSchedulerFake {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/fixtures/fake.rs:39
```

**Who calls it (production files).** core 8 (`file_analysis/streaming/service.rs`, `file_analysis/project/service.rs`,
`file_analysis/service.rs`, `storing/service.rs`, `storing/errors.rs`, `cross_file/errors.rs`,
`inbound/use_cases/lint/use_case.rs`, `lint/errors.rs`); SDK 3 (`domain/capacity/types.rs`, `lint/composition.rs`,
`lint/types.rs`); command line 1 (`query/run/composition.rs`). The three run sites, each once per set:

```text
self.scheduler.run(&mut jobs, count)?;  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/streaming/service.rs:130
self.scheduler.run(&mut workers, count)?;  @f4ae3bd802:crates/ryo/crates/core/src/application/storing/service.rs:108
.run(std::slice::from_mut(&mut job), JobCount(1))?;  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/project/service.rs:235
```

The first gives one job per file (`count` = the run's files); the third runs one job on the pool so that a language's
own parallel work (Rust's `JobSchedulingPort`) runs on the edge's pool, never a pool of its own. Main's `storing` also
writes the ordered-collect helper every caller needs (decision 2):

```text
/// Main's private ordered collect over the port; one of the three copies `SpreadUseCase` replaces.
fn spread<T>(  @f4ae3bd802:crates/ryo/crates/core/src/application/storing/service.rs:81
```

Built at the edges and handed in:

```text
Arc::new(scheduler::factory::rayon(workers))  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:187
Self::scheduler(Arc::new(scheduler::factory::rayon_over(pool)), workers)  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:268
/// The SDK's pool: one shared scheduler and its count; why the port must stay object-safe.
pub struct WorkerPool(Arc<dyn SchedulerPort>, WorkerCount);  @f4ae3bd802:crates/ryo/crates/sdk/src/domain/capacity/types.rs:11
Arc::new(scheduler::factory::rayon(started)),  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:84
scheduler: Arc<dyn SchedulerPort>,  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:121
```

Pool sizing lives in `values` (decision 3): `workers_to_start(asked, machine)` and its three count types, same lines
on both sides (quoted in section 3).

**Proof.** 7 test functions (rayon `succeeds`, `refuses`; sequential `succeeds`, `refuses`; fake `succeeds`,
`refuses`, `fails`), 9 case rows in them (3 + 2 + 4), and the 2-row contract (`every_job_runs_once`,
`no_jobs_run_no_job`; it also asserts no more jobs at once than workers) run against both adapters. Plus the core
bench workload `benches/performance/scheduler/bench.rs` (section 8). Callers' tests stand the port in with
`SchedulerFake` (core lint fixtures: `given.rs`, `lookups.rs`, `runs.rs`, `worlds.rs`, `measures.rs`, `rules/test.rs`)
and `CountingSchedulerFake` (lint `measures.rs`: heap blocks allocated per file job).

**Tastemaker entries.** No `crate-scheduler` or `nu-hex-scheduler` entry on either side. The shared rule
`port-takes-no-settings` holds the port's main property, with a scenario named for it:

```text
id = 'scheduler-tells-its-worker-count'  @f4ae3bd802:tastemaker/rules/port-takes-no-settings/0.1.0/rule.toml:78
```

## 3. On the perf branch (2a207464c)

**Where.** Same folder, 200 lines without tests and fixtures (interface 26, types 14, errors 15, factory 22,
adapters 4, rayon 6 + 108, sequential 4 + 1); fixtures unchanged (144).

**The contract actually called.** `run` unchanged; one default method added:

```text
/// The tip's port, the same trait with `on_owner` added; the draft keeps both methods.
pub trait SchedulerPort: Send + Sync + std::fmt::Debug {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:8
/// The tip's default `on_owner` (one `run` of one job); the draft drops the default body.
fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError> {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:11
self.run(&mut [Box::new(|_| job())], JobCount(1))  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:12
/// The tip's rayon override that pins the job to pool thread 0; kept so lint reaches its thread-local session.
fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError> {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:50
if pool.current_thread_index() == Some(0) {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:53
pool.broadcast(|worker| {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:59
```

Its doc: "Runs a session operation on the same worker for every invocation on this pool." The rayon adapter runs the job
on pool thread 0 (directly when already there, by `install` on a one-thread pool, by `broadcast` otherwise; the
broadcast path `expect`s a mutex). The sequential adapter is an empty file:

```text
//! The scheduler port, implemented in order on the calling thread, on one worker.  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/adapters/sequential/adapter.rs:1
```

**Public items: 9** (main's minus `sequential`, plus `on_owner`), plus the same 4 behind `fixtures`.

**Who calls it.** Only the SDK (5 files: `capacity/types.rs`, `lint/composition.rs`, `lint/types.rs`, `lint/entry.rs`,
`lint/rows.rs`) and core's `lint/errors.rs` (the error type); the command line no longer names it. Nothing calls `run`
in production. `on_owner` is called three times:

```text
match Arc::clone(&engine.scheduler).on_owner(&mut job) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:62
drop(Arc::clone(&self.engine().scheduler).on_owner(&mut || close(session)));  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:86
let report = match Arc::clone(&engine.scheduler).on_owner(&mut job) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:62
Arc::new(scheduler::factory::rayon(workers))  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:35
Self::scheduler(Arc::new(scheduler::factory::rayon_over(pool)), workers)  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:73
pub scheduler: Arc<dyn SchedulerPort>,  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:135
use crate::outbound::scheduler::errors::SchedulerError;  @2a207464c:crates/ryo/crates/core/src/inbound/use_cases/lint/errors.rs:8
```

Why `on_owner` exists: the lint session is kept per thread, and the batch it holds is not `Send` (12 `Rc<` lines in
`batch.rs`), so every round must land on the thread that holds it:

```text
static SESSIONS: std::cell::RefCell<HashMap<usize, Live>> = Default::default();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:4
/// The lint session's batch, holding `Rc`s and so not `Send`; why every round must land on its owner thread.
pub struct Batch {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:102
```

**The proof of concept bypasses the port.** It spreads its jobs with rayon directly, on whatever pool it is running
in; it lands on the edge's pool only because `on_owner` put the session on that pool's thread 0:

```text
use rayon::prelude::*;  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:3
/// The tip's job runner, which reaches rayon without the port; `SpreadUseCase` replaces it.
pub fn run<I, T, F>(jobs: I, work: F) -> (Vec<T>, f64)  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:5
let results: Vec<_> = jobs.into_par_iter().map(|job| {  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:12
```

Four callers, each once per set: file shards, cross-file shards, rule admission chunks, report chunks:

```text
let (results, children) = jobs::run(&shards, |shard| {  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:193
let _budget = finish::PoolBudget::for_workers(shards.len());  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194
let (parts, cpu) = session::jobs::run(0..count.min(programs.len()), run_shard);  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:312
let (_, cpu) = ryo_executor::check_session::jobs::run(chunks, |chunk| {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:614
let (parts, child_cpu) = ryo_executor::check_session::jobs::run(chunks, render_chunk);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:742
```

The `f64` is CPU on threads other than the session's, summed into the bench images' printed `worker_cpu`:

```text
last.worker_cpu += self.child_cpu() - previous_children;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:344
```

**Pool sizing**, in `values`, unchanged from main:

```text
/// Pool sizing in `values` (0 asked starts the machine's count); moves here as `WorkersToStartUseCase`.
pub fn workers_to_start(asked: WorkersAsked, machine: MachineWorkers) -> StartedWorkers {  @2a207464c:crates/ryo/crates/values/src/domain/runs/service.rs:7
/// The asked worker count; moves here unchanged.
pub struct WorkersAsked(pub usize);  @2a207464c:crates/ryo/crates/values/src/domain/runs/types.rs:23
/// The machine's worker count; folds into `WorkerCount`.
pub struct MachineWorkers(pub u32);  @2a207464c:crates/ryo/crates/values/src/domain/runs/types.rs:117
/// The started worker count; folds into `WorkerCount`.
pub struct StartedWorkers(pub u32);  @2a207464c:crates/ryo/crates/values/src/domain/runs/types.rs:121
/// The SDK reads the machine's cores here; the edge keeps doing it so the scheduler does no I/O.
pub(crate) fn machine_workers() -> ryo_values::domain::runs::types::MachineWorkers {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/connections.rs:4
```

**Proof.** 5 test functions (rayon 2, fake 3), 7 case rows; the contract runs against the rayon adapter only. Nothing
tests `on_owner` on the tip. The core bench workload still imports `sequential`, so it does not build on the tip
(section 8).

**Two more scheduling contracts exist, on both sides unchanged** (decision 5): the benchmark crate's own port, a thread
per task, and the Rust language's crate-internal port over the caller's pool:

```text
/// The benchmark harness's port: a thread per task so waiting tasks cannot deadlock; stays in benchmarks.
fn run_all(&self, tasks: Vec<Box<dyn FnOnce() + Send + '_>>);  @2a207464c:crates/ryo/crates/benchmark/src/outbound/scheduler/interface.rs:8
/// A language crate's private port over the caller's pool; stays in languages, which may import only `language`.
fn run(&self, jobs: &mut [Box<dyn FnMut() + Send + '_>]);  @2a207464c:crates/ryo/languages/rust/src/outbound/job_scheduling/interface.rs:8
```

**The parked branch d2502dca4** puts the four callers behind the port: `jobs::run` takes the scheduler and makes one
`run` call per set, from inside `on_owner`; the executor drops rayon; the SDK hands `engine.scheduler` down as
`Batch.scheduler`. Port unchanged.

```text
/// The parked branch's runner over the port; the body `SpreadUseCaseImpl` takes, without the clock.
pub fn run<I, T, F>(scheduler: &dyn SchedulerPort, workers: usize, jobs: Vec<I>, work: F) -> (Vec<T>, f64)  @d2502dca4:crates/ryo/crates/executor/src/check_session/jobs.rs:11
```

Measured (bead ryo-fmx3.1.13.23.1): short-check PASS, receipts identical on four workspaces; quiet
pairs against landing-139 on the Tastemaker check: one worker 21.79 -> 21.71 s CPU, ten workers 32.24 -> 31.95 s, wall
12.13 -> 11.78 s, peaks within 1.3%. Within noise: going through the port costs nothing measurable.

## 4. What changed between them

| Change | Commit | Why | Lost that should not have been? |
|---|---|---|---|
| `on_owner` added (default method + rayon override) | 753bddbb90, "Schedule all shard work on the supplied pool and keep session state on its owning worker" | the same commit replaced `std::thread::scope` spawns in the shard, cross-file and admission code (then under `engine/benches/vec`) with `jobs::run` over rayon's current pool; `on_owner` makes that pool the edge's and pins the thread-local session | no measurement recorded for it; no test until d2502dca4 |
| sequential adapter, its test file and `factory::sequential` deleted | 89d89c5c6c (stage 2 "never-used items") | nothing on the tip called it | **yes**: a designed adapter dropped because nothing called it (owner: contracts are not dead code); 2 test functions and 2 case rows went; the core bench workload broke |
| the adapter body emptied to its doc line | 551980284c | follow-on clean-up | as above |
| every production `run` call gone | core's `file_analysis`, `storing`, `cross_file` deleted in stages 1 and 2 | the proof of concept replaced them and calls rayon itself | the port's one-place guarantee ("no other crate spreads jobs") is gone; the edge's pool is reached only by the implicit current-pool rule |

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

The listing is `outbound/scheduler/api.txt`: 39 public lines (8 USE CASES, 22 PORTS, 9 FACTORIES).
On main 9 public items (+4 behind `fixtures`), on the tip 9 (+4).

**The claim it starts from.** The plan's first draft, "[exists, unchanged]", with `run` and
`on_owner`, and the executor's `jobs::run` going behind it as on d2502dca4. Checked: `run` is unchanged since main;
`on_owner` is the tip's (not main's). The claim misses that the sequential adapter is gone on the tip, that the
`jobs::run` callers need an ordered collect (written three times: main's `storing::spread`, the tip's `jobs::run`,
d2502dca4's `jobs::run`), that pool sizing sits in `values` with no home, and that two other scheduling contracts
exist. The items below answer each.

- `SchedulerPort::run`: main verbatim. The port stays object-safe so the SDK can keep one `Arc<dyn SchedulerPort>`;
  callers in the tree hold it as `Arc<dyn SchedulerPort>` (lint, project's `SpreadService`, the SDK).
  Its doc gains one sentence, held by a contract row: **within one `run`, every call of one worker is on one
  thread.** Both adapters already do this (a rayon worker is one `scope.spawn` that loops; sequential is the caller's
  thread). The store relies on it: its pools are thread-local and a store is made on the worker's thread.
  The doc also states three limits, read from the same code: (a) the promise is per `run`, not across runs
  (worker k of the scan run and of the cross-file run may be different threads); (b) while a job waits on nested work
  on the same pool, rayon may run another worker's whole loop on that thread, so one thread may hold two workers'
  thread-local state at once; (c) the boxed closures are dropped by the caller on the caller's thread after `run`
  returns, so state bound to a thread (the store's pool share, whose `Drop` restores `POOL_LIMIT`; pooled tables,
  whose `Drop` returns columns to the dropping thread) is made **and dropped inside one job**, as the tip does
  (`PoolBudget` made and dropped per shard job). Callers that need it run one job per worker share.

  ```text
  let _budget = finish::PoolBudget::for_workers(shards.len());  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194
  POOL_LIMIT.with(|limit| limit.set(self.0));  @2a207464c:crates/ryo/crates/executor/src/finish.rs:182
  ```

- `SchedulerPort::on_owner`: kept as build 139 has it (decision 1, M19)
  (`@2a207464c:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:11`), with **no default body**
  (`no-default-trait-methods`; interface-shape 0.2.0), so every implementer answers it: the rayon and rayon_over
  adapters
  with the tip's rayon override (`adapter.rs:50-66` at 2a207464c: pool thread 0 directly when already there, `install`
  on
  a one-thread pool, `broadcast` to worker 0 otherwise, the broadcast mutex locked with
  `.lock().unwrap_or_else(PoisonError::into_inner)` in place of `expect("session owner")`, decision 8);
  the counting fake delegates inline to its counting run for one job and replaces its vector. Empty workers clear it
  and succeed. Sequential and SchedulerFake call inline; a pool that could not
  be built and `FailingSchedulerFake` answer `Unavailable`. d2502dca4's three rows are contract rows under their own
  names (`run` from inside `on_owner`, 1, 2 and 10 workers), and a further row holds pool worker zero across two
  distinct callers; inline adapters use each invoking thread.
- No `impl SchedulerPort for Arc<P>` (decision 7, `no-sync-in-public-api`): a holder of `Arc<dyn SchedulerPort>` calls
  through it by deref, and `SpreadUseCaseImpl::new` takes the `Arc` itself.
- `sequential(kit)`: restored from main with its adapter and its 2 test functions; the core bench workload needs it and
  it is the designed one-thread adapter (owner: a designed contract is never dropped because nothing calls it).
- `SpreadUseCase::spread(&self, Vec<J>, impl Fn(J) -> T + Sync) -> Spread<T>`, built by
  `SpreadUseCaseImpl<I>::new(Arc<dyn SchedulerPort>, WorkerCount, I)` at the edge (decision 2); the struct is generic
  over the `I` it keeps, since `Instruments` is not object-safe. One `run` call for a set of
  owned jobs, answers in job order. The body is d2502dca4's `jobs::run`
  (`@d2502dca4:crates/ryo/crates/executor/src/check_session/jobs.rs:11`) with no clock: `Spread<T>` holds only `values`.
  It enters `scheduler.spread` only; each adapter enters `scheduler.job` around one job. It is written to the workspace
  lints (decision 8): no owner thread id, `usize::try_from` and `.get(..)` for the job index, locks through
  `unwrap_or_else(PoisonError::into_inner)`, and its invariants checked by `assert!`s under `# Panics`.
  It hands `run` exactly `min(workers, jobs.len())` closures, at least 1, so a caller sizing a per-worker share passes
  the same number (perf row 54; the tip's `shards.len()`). It panics on more than `u32::MAX` jobs, as d2502dca4
  does (`jobs.rs:34`); jobs are files or shards. A port refusal panics (jobs.rs:35). Callers that hold
  borrowed jobs (`&shards`, `0..count` on the tip) collect a `Vec` once per set: one allocation per set, nothing per
  job.
  Build 139's off-thread CPU (`child_cpu`, printed as `worker_cpu`) is the profiling adapter's reading at the
  `scheduler.off_owner_job` point (section Profiling).
- `WorkersToStartUseCase::workers_to_start(&self, WorkersAsked) -> WorkerCount`, built by
  `WorkersToStartUseCaseImpl<I>::new(machine: WorkerCount, I)` (decision 3); the body is `values`
  `runs/service.rs:7-12` at
  2a207464c, unchanged. `MachineWorkers` and `StartedWorkers` fold into `WorkerCount`: three newtypes of one `u32`
  worker
  count become one. The edge reads the machine (`std::thread::available_parallelism`, the SDK's `machine_workers`) and
  passes it in; the scheduler does no I/O.
- The crate has no Cargo features. Private unit tests exercise the scheduler implementations.
  Test doubles are private to tests. The allocation binary owns its counting fixture and HeapBlocks.
- Placement inside the crate (nu-hex): `src/outbound/scheduler/` as on main (with `adapters/rayon_over`); the two use
  cases in `src/inbound/use_cases/{spread, workers_to_start}/` (section 5t Files). No `application/` or `domain/`
  directory. `lib.rs` re-exports flat (`ryo_scheduler::SchedulerPort`).

**Types other sheets name from here.** `ryo_scheduler::WorkerCount`, `ryo_scheduler::SchedulerPort`
(application/project: `SpreadService::new(Arc<dyn SchedulerPort>, WorkerCount, I)`), `SchedulerError` (project's
payload-free `CrossFileError::WorkersFailed` maps a refusal; lint preserves its Display), the use cases
`SpreadUseCase` (lint, held through `LintEnv`)
and `WorkersToStartUseCase` (the SDK's and the command line's compositions), and `Arc<dyn ryo_scheduler::SchedulerPort>`
held by the SDK. Not redefined anywhere else in the drafts: `check-types.py` over the folder is the check.

WorkersAsked, JobCount, JobNumber, WorkerCount and HeapBlocks keep private storage with a From conversion in each
direction.

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". USE CASES: `SpreadUseCase` (with
`Spread`) and `WorkersToStartUseCase` (with `WorkersAsked`), and their public conversions. PORTS: `SchedulerPort` (`run`,
`on_owner`) and its five types; it stays here because project and lint use it, two unrelated crates (and the SDK).
FACTORIES: the two use cases' `Impl::new`, the three adapter factories and no test doubles. The free `spread` and
`workers_to_start` are listed under NO LONGER PUBLIC.

**Surface audit.** Across external listings, probes and dataflow paths, no caller names SchedulerPoint, its variants,
its conversion, the three test doubles, blocks or HeapBlocks. Build 139 has no caller of these in the sources moved
by project, lint, SDK or CLI. Their test code owns its doubles. External consumers see stable PointName values.
NoWorkers stays reachable as a SchedulerError variant. The From pairs, error formatting and Spread.values serve
the public signatures. Private adapter tests check each implementation (D8).

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-scheduler`, `nu-hex-scheduler`,
`idiomatic-rust`; tm-entries.md):
rows V65 and V67 (scheduler's part) FIXED.

- **Factories named for their adapters, never flat** (V65, V67):
  `ryo_scheduler::outbound::scheduler::factory::rayon(workers, kit)` builds `SchedulerRayonAdapter`,
  `ryo_scheduler::outbound::scheduler::factory::rayon_over(pool, kit)` builds `SchedulerRayonOverAdapter` (its own
  adapter
  directory `adapters/rayon_over/`: a pool the caller
  owns, which Tastemaker hands in its composition now that the SDK's `From<Arc<ThreadPool>>` goes, SDK V69),
  `ryo_scheduler::outbound::scheduler::factory::sequential(kit)`
  builds `SchedulerSequentialAdapter`. All three pub(crate) adapters; the factories return `impl SchedulerPort`.
- No `impl SchedulerPort for Arc<P>` (`no-sync-in-public-api`): a holder of `Arc<dyn SchedulerPort>` calls through it
  by deref.
- `SchedulerError::Unavailable.reason: SchedulerFailure` (errors too, owner).
- The successful and refusing doubles live in `fixtures/fake.rs`. The allocation binary counts privately in
  `HeapBlocks`, one per job of the last run (decision 9), and
  `SchedulerFake` (runs) and `FailingSchedulerFake` (fails) replace `fails: bool` (F12).

**Files.**

The crate bench is benches/performance.rs. Integration tests include tests/fit.rs for caller and adapter behavior.
The points binary checks point coverage. The spread_allocations and counting_allocations binaries isolate dhat.

```text
crates/ryo/crates/outbound/idiomatic-sh-ryo-scheduler/src/
├── lib.rs   # the crate root and its flat re-exports
├── cases.rs   # the case-table harness, test-only
├── outbound.rs   # module file: `mod` lines
├── outbound/   # the outbound port and its adapters
│   ├── scheduler.rs   # module file: `mod` lines
│   └── scheduler/   # the `scheduler` concept
│       ├── interface.rs   # SchedulerPort (run, on_owner; no default body)
│       ├── types.rs   # JobCount, JobNumber, WorkerCount, SchedulerFailure, SchedulerPoint
│       ├── constants.rs   # the outcome names RAN, NO_WORKERS, UNAVAILABLE (pub(crate))
│       ├── errors.rs   # SchedulerError
│       ├── factory.rs   # rayon, rayon_over, sequential
│       ├── adapters.rs   # module file: `mod` lines
│       ├── adapters/   # one directory per adapter
│       │   ├── rayon.rs   # module file: `mod` lines
│       │   ├── rayon/   # the `rayon` concept
│       │   │   ├── adapter.rs   # SchedulerRayonAdapter
│       │   │   └── adapter_test.rs   # the adapter's tests
│       │   ├── rayon_over.rs   # module file: `mod` lines
│       │   ├── rayon_over/   # the `rayon_over` concept
│       │   │   ├── adapter.rs   # SchedulerRayonOverAdapter
│       │   │   └── adapter_test.rs   # the adapter's tests
│       │   ├── sequential.rs   # module file: `mod` lines
│       │   └── sequential/   # the `sequential` concept
│       │       ├── adapter.rs   # SchedulerSequentialAdapter
│       │       └── adapter_test.rs   # the adapter's tests
│       ├── adapter_test.rs   # private adapter behavior tests
│       ├── fixtures.rs   # private test doubles under cfg(test)
│       └── fixtures/   # private unit-test doubles
│           ├── fake.rs   # private successful and refusing ports
│           └── fake_test.rs   # test child included once by fake.rs through #[path]
├── inbound.rs   # module file: `mod` lines
└── inbound/   # the use cases the crate offers
    ├── use_cases.rs   # module file: `mod` lines
    └── use_cases/   # one directory per use case
        ├── spread.rs   # module file: `mod` lines
        ├── spread/   # the `spread` concept
        │   ├── interface.rs   # SpreadUseCase
        │   ├── types.rs   # Spread<T> { values }
        │   ├── use_case.rs   # SpreadUseCaseImpl
        │   └── use_case_test.rs   # tests the implementation with private case tables
        ├── workers_to_start.rs   # module file: `mod` lines
        └── workers_to_start/   # the `workers_to_start` concept
            ├── interface.rs   # WorkersToStartUseCase
            ├── types.rs   # WorkersAsked
            ├── use_case.rs   # WorkersToStartUseCaseImpl
            └── use_case_test.rs   # tests the implementation with private case tables
```

- Tastemaker entries this crate relies on (placed in tm-entries.md):

  ```toml
  # the drafted Tastemaker entry: only an adapter names rayon
  { alias = "one-place-spreads-jobs", rule = "idiomatic.arch/client-at-adapter", include = ["crates/{domain,application,outbound,inbound,edges}/**/src/**/*.rs"], exclude = ["**/fixtures/**", "**/*_test.rs"], params = { libraries = ["rayon::*"] }, description = "Only an adapter names rayon: jobs are spread through ryo_scheduler's port (the scheduler's two rayon adapters; no engine crate spreads jobs itself)." }
  ```

  (intent: promise 6; globs: every engine crate's source; a non-adapter `use rayon` is the finding).

## 6. Proof it brings

| Test | Source | Fate |
|---|---|---|
| rayon `succeeds`, `refuses` (3 rows) | main and tip `adapters/rayon/adapter_test.rs` | carried; the contract over 1, 2 and 10 threads |
| sequential `succeeds`, `refuses` (2 rows) | main `adapters/sequential/adapter_test.rs` | carried (restored-main) |
| fake `succeeds`, `refuses`, `fails` (4 rows) | main and tip `fixtures/fake_test.rs` | carried |
| private adapter tests (2 rows, peak <= workers) against rayon and sequential | main `fixtures/contract.rs` | restated in adapter_test.rs |
| `run_from_inside_on_owner_runs_every_job_once_over_{one,two,ten}_workers` | d2502dca4 rayon test | contract rows under their own names; real adapters and SchedulerFake run unmetered success cases; the counting fake has its dhat cases and the failing fake only refusal cases |
| two callers reach the same pooled worker zero, or each runs inline | none (the tip's doc, `interface.rs:9-10`) | **missing**: new contract row |
| `on_owner` over a pool that could not be built, and over `FailingSchedulerFake`, answers `Unavailable` | none | **missing**: new rows in the rayon adapter's and the fake's `refuses`/`fails` |
| `a_set_of_jobs_is_one_port_call_and_answers_in_admission_order`, `an_empty_set_is_one_call_with_no_jobs` | d2502dca4 `jobs.rs` | restated as `spread` tests (in `spread/use_case_test.rs`, through `SpreadUseCaseImpl` over a recording fake port) |
| jobs off the calling thread are the only ones counted in `worker_cpu` | build 139 `jobs.rs:13-15` | **missing**: outbound/profile's row `spread_counts_only_the_cpu_of_jobs_off_the_calling_thread` (its tests.tsv, ledger L51), its one home |
| a `run` from inside a job of another `run` finishes, every inner job once (1, 2 and 10 workers) | none | **missing**: new contract row |
| a panicking job reaches the caller once the set ends | build 139's `par_iter` (`jobs.rs:12`); the command line's `catch_unwind` (`cli/src/resources.rs:93`) | **missing**: new contract row |
| a worker stays on one thread for the whole run | none | **missing**: new contract row |
| `workers_to_start` `succeeds` (3 rows: `none_asked_starts_the_machines`, `fewer_than_the_machine_starts_what_was_asked`, `more_than_the_machine_starts_the_machines`) | main and tip `values/src/domain/runs/service_test.rs` | restated in the sizing unit test (`MachineWorkers`/`StartedWorkers` read as `WorkerCount`) |
| `Arc<dyn SchedulerPort>` runs every job once (the contract's 2 rows over `Arc::new(rayon(..))`, called by deref as `&*Arc<dyn SchedulerPort>`) | none | **missing**: private adapter test |
| no crate but this one names `rayon::` to spread jobs | none | **missing**: a check (section 9) |

Planted bugs the rows catch: a job run twice or skipped (every_job_runs_once); more jobs at once than workers (peak);
a worker moved between threads mid-run (new row); a deadlock when `run` is called from inside `on_owner` (d2502dca4
rows); `spread` answers out of order (restated); `on_owner` moved off its thread between calls (new row); the calling
thread's own CPU counted as `worker_cpu` (outbound/profile's row).

## 7. Perf gains it carries

Rows of `perf-gains.tsv` whose crate column names the scheduler:

| Row | Gain | State | What in the draft keeps it |
|---|---|---|---|
| 54 | per-worker memory budget `PoolBudget::for_workers`, ten workers, peak down 7 to 10% (fastapi 997 -> 933 MiB, dagster 3,140 -> 2,829; the one-worker 1,257.5 -> 480.1 MiB is row 7's) | live | `WorkerCount` is the one count type, given by the edge to `rayon(workers, kit)` and `SpreadUseCaseImpl::new`; the port never tells it (rule `port-takes-no-settings`). The tip divides by the set's active shard count, `shards.len()` = `count.min(jobs.len())` (`worker.rs:127`, `:194`), set and restored inside each shard job. The divisor stays that active count (what `spread` hands `run`), and the share is made and dropped inside the job (section 5, limit (c)); the store's `Stores::worker(WorkerShare)` is called inside each job with the workers active in it. |
| 13 | many workers sharing a frozen prepared set: ten cores fastapi 3.619 -> 1.380 CPU-s, 838 -> 387 MiB | upgrades.md section 4, first build | `run`'s closures borrow (`+ '_`), so every worker can borrow the call’s shared prepared records without copying them; jobs are `Send`, shared state must be `Sync`. The gain itself lands in programs, symbols and screen, from the first build (owner D7, BUILD.md); the scheduler only must not force owned or `'static` jobs. |

Related, not in the crate column: row 37 (pools for columns and tables, -14 to -17%) relies on the same
thread-per-worker property in the contract, and on tables being dropped inside the job that made them, never by
a closure the caller drops (section 5, limit (c)). d2502dca4 (port in the path) measured within noise (section 3), so
the port has no cost to defend; the scheduler's own cost at ten workers was never isolated (review-performance,
"the scheduler's own cost: not measured").

**Lands inside this crate alone under the draft:** d2502dca4's whole change (the executor's jobs behind
the port) reduces to lint calling `spread`, and any later change to how lint's sets are handed out (the two mutexes per
job, a chunked queue, slot layout) is inside `spread` or an adapter; project's cross-file `SpreadService` shards over
`run` itself, so a change to its sharding is project's. 753bddbb90's first half (stop spawning threads
per shard; use the edge's pool) is unnecessary: callers already spread on the edge's pool.
**Still crosses:** 753bddbb90's second half (the session pinned to a thread) stays as `on_owner` (M19); row 54 touches
the store and the edge (the scheduler only supplies the type); row 13 crosses programs, symbols and screen (frozen
shared state), not the scheduler. The ten-worker wall bar is decided before the first file is read:
programs', not this crate's.

For upgrades.md §4, lend all nonempty shards the shared set through the existing borrowing callback. Require 412
fastapi bindings at both one and six shards. At fixed affinity, the absolute median Ir difference divided by one-shard
median Ir must fit the fresh one-shard self-floor. Price ordinary G1 separately. Ten-worker prep targets 0.351 CPU-s.

## 8. Benchmarks that cover it

| Benchmark | Today (tip) | After the draft |
|---|---|---|
| core `performance` bench, scheduler workload: builds a pool and runs 64 jobs on `rayon`, `rayon_over`, `sequential` | imports the three factories (quoted below the table): **does not build on the tip** (`sequential` gone; also found by bead ryo-fmx3.1.13.23.1) | moves with the crate (`benches/performance/scheduler/bench.rs`), the factories handed `LocalOff`, with benches added for `spread`, `workers_to_start` and `on_owner`; builds again because `sequential` is restored |
| Ruff, Clippy, Oxlint linter benchmarks (`languages/*/benchmarks/linters/*/composition/measure.rs`) | build the engine through `benchmark`'s `EngineLocalAdapter::pool()`, a rayon pool sized by `RAYON_NUM_THREADS`, handed to `WorkerPool::from(Arc<rayon::ThreadPool>)`, which calls `rayon_over`; their verification shards run on the benchmark crate's own port (`benchmark::outbound::scheduler::factory::threads()`) | The benchmark calls WorkerPool::try_default(kit.clone()) once. The SDK builds the pool, reads its actual width and calls rayon_over. An external caller with a scheduler uses WorkerPool::over. The benchmark's own port is the benchmarks sheet's (decision 5) |
| Tastemaker check, one and ten workers (the bar row; `gates.tsv` ten-worker columns) | the session on thread 0 by `on_owner`; shards by `jobs::run` over rayon; `worker_cpu` printed from `jobs::run`'s `f64` | the session stays on pool thread 0 through `on_owner` (M19); shards by `spread`; `worker_cpu` printed under build 139's name by the profiling adapter at `scheduler.off_owner_job` in the measuring images, so the printed split is build 139's |

The workload's import, the same line on both sides:

```text
use ryo_core::outbound::scheduler::factory::{rayon, rayon_over, sequential};  @2a207464c:crates/ryo/crates/core/benches/performance/scheduler/bench.rs:8
use ryo_core::outbound::scheduler::factory::{rayon, rayon_over, sequential};  @f4ae3bd802:crates/ryo/crates/core/benches/performance/scheduler/bench.rs:8
Ok(WorkerPool::from(std::sync::Arc::new(  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/adapter.rs:82
Arc::new(benchmark::outbound::scheduler::factory::threads()),  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/measure.rs:168
```

No benchmark names `JobCount`, `JobNumber` or `SchedulerError` outside the core workload.

## 9. Checks

IMPORTS: measure
CROSSED: per set (one request phase)

- **Directions.** Imports one Ryo crate, `measure` (the services take the injected
  `I: ryo_measure::instruments::interface::Instruments`;
  PATTERN.md section 9). Outside crates: `rayon` (adapter), `thiserror` (error); `dhat` in dev-dependencies
  (`CountingSchedulerFake`). No `cpu-time`: `InstrumentsRunCountersAdapter` is ryo_profile's. Imported by:
  application/project (`SchedulerPort`, `WorkerCount`), inbound/lint, the SDK and the command line. Same-layer imports
  are allowed
  when acyclic (decision 6).
- **How often.** `run` (and `spread`) once per set of jobs: per request phase. The job closure is called once per job:
  per file-shard, project-shard, admission or delivery chunk. That one indirect call per job is
  the only `dyn` crossing (decision 4).
- **Layout words.** None in any signature.
- **Settings.** The port takes and gives no setting: `port-takes-no-settings` and its scenario
  `scheduler-tells-its-worker-count` hold it as written. The count goes to the factory.
- **One place spreads jobs.** No check holds it on the tip (the tip's executor imports `rayon::prelude`).
  Cheapest enforcement: Cargo, by `rayon` appearing only in this crate's manifest among Ryo's engine crates (the corpus
  adapter's `par_iter` at `core/src/outbound/corpus/adapters/ignore/adapter.rs:163` and the Rust language's
  `JobSchedulingPort` adapter are the two other `rayon` users; both run on the caller's pool), plus the Tastemaker
  rule `one-place-spreads-jobs` (section 5t).
- **Tastemaker.** `crate-scheduler`, `nu-hex-scheduler` entries (per the plan's first draft), and
  `one-place-spreads-jobs` (section 5t).

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **`on_owner`: kept, as build 139 has it (M19).** Example: `SESSIONS` is a `thread_local!`
   (`session/entry.rs:4`) holding a `Batch` with `Rc`s, and three SDK calls run every round through `on_owner`
   (`entry.rs:62`, `:86`, `rows.rs:62`). Main had no such method; it ran single jobs through `run(.., JobCount(1))`
   (`project/service.rs:235`) with no thread promise. Owner: "take what we already learned and just put it into a
   sensible architecture": lint keeps its thread-local session and reaches it on the pool's owner thread (inbound/lint
   decision 4). What we get: build 139's mechanism, with no default body, held by contract rows. Settled.
2. **`spread` in the scheduler, public?** Example: the same 20-line ordered collect exists as main's
   `storing::spread` (`service.rs:81`), the tip's `jobs::run` and d2502dca4's `jobs::run`, called from four places
   (file shards, cross-file shards, admission chunks, report chunks). Why: one definition per concept, and a change
   to how lint's sets are handed out then lands here alone (aim 3); project's cross-file `SpreadService` shards over
   `run` itself. **Pick: yes, public, as the use case
   `SpreadUseCase::spread`, the scheduler and worker count given at `new`.**
   Accepted (owner: accept all picks for now): the "run these jobs, collect answers in order" helper lives here,
   public, as `spread`.
3. **Pool sizing moves here from `values`?** Example: `workers_to_start(asked: WorkersAsked, machine:
   MachineWorkers) -> StartedWorkers`(`values/src/domain/runs/service.rs:7`), called by the SDK's composition and
   the command line; `MachineWorkers`, `StartedWorkers` and the scheduler's `WorkerCount` are three `u32` newtypes for
   one count. Why: `values` dissolves and every item needs a home by concept; how many workers run jobs is this
   crate's concept. **Pick: move, as the use case `WorkersToStartUseCase` (the machine's count at `new`); fold both
   into `WorkerCount`.**
   Accepted (owner: accept all picks for now): `workers_to_start` moves here, and the three worker-count types fold
   into `WorkerCount`.
4. **Jobs stay `Box<dyn FnMut(JobNumber)>`?** Example: `run`'s first parameter on both sides (`interface.rs:17`).
   The owner's rule asks hot paths to fix the implementation's type at compile time. A generic
   `run<W: FnMut(JobNumber) + Send>(&self, workers: &mut [W], ..)` makes the port not object-safe, so the SDK's
   scheduler would need a type parameter or an enum of adapters. The `dyn` here is one indirect call per shard or
   admission/delivery chunk, and d2502dca4
   measured the whole route within noise. **Pick: keep main's signature; callers bind the port as a generic where they
   can.**
   Accepted (owner: accept all picks for now): jobs stay boxed closures.
5. **The two other scheduling contracts.** Example: the benchmark crate's `SchedulerPort::run_all` (a thread per task,
   because "one that waits for another's result must be given its own worker", `benchmark/.../interface.rs:5`) and
   the Rust language's `pub(crate) JobSchedulingPort` (runs on the caller's pool, `job_scheduling/interface.rs:8`).
   They are not the same contract: `run_all` must give each task its own thread (a bounded pool would deadlock its
   waiting tasks), and a language may import only `outbound/language`, so it cannot name this crate. **Pick: leave both
   where they are; the benchmarks sheet and the languages sheet carry them; the ledger records them as not this
   sheet's.** A third, in another product, is Tastemaker's own one-job port (named so nothing is lost; not Ryo's tree):

   ```text
   /// Tastemaker's own one-job port, another product's; named so nothing is lost.
   fn run(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError>;  @2a207464c:crates/tastemaker/crates/core/src/outbound/scheduler/interface.rs:10
   ```

   Accepted (owner: accept all picks for now): the benchmark crate's and the Rust language's "run these jobs" contracts
   stay where they are.

6. **Same-layer imports.** Example: an outbound crate naming `ryo_scheduler::WorkerCount`: outbound importing outbound,
   which the plan's direction table did not list and check-graph.py's MAY allows. Why: a crate
   sizing its pools by the worker count the edge decided keeps the scheduler's one count type; the scheduler imports
   nothing outbound, so no cycle is possible. **Pick: same-layer imports allowed when acyclic, written into the
   directions of `checks/check-graph.py`.** The edge supplies WorkerCount. The table factory receives
   ryo_table::WorkerShare (store decision 6).
   Accepted (owner: accept all picks for now): same-layer imports are allowed when there is no loop, written into the
   plan.

7. **How the SDK names the scheduler it holds.** Example: the SDK's `Linter` holds lint's use case and one concrete
   scheduler, `rayon_over(..)`; `rayon_over` returns `impl SchedulerPort`, which a struct field cannot name on stable
   Rust. **Pick: hold it as `Arc<dyn SchedulerPort>`** (one indirect call per set) rather than making the rayon
   adapter's type public (the rejected option: a named `pub struct ryo_scheduler::RayonScheduler` returned by `rayon`
   and
   `rayon_over`, which bends the factory rule that factories return `impl Port`); no blanket
   `impl SchedulerPort for Arc<P>` (`no-sync-in-public-api`): a holder calls by
   deref, and `SpreadUseCaseImpl::new` takes the `Arc` itself, so no caller passes `&*pool` per call.
   Accepted (owner: accept all picks for now): the SDK holds the scheduler as `Arc<dyn SchedulerPort>`; no blanket
   `Arc<P>` impl.

8. **How the moved `jobs::run` body and the `on_owner` override meet the workspace lints.** Example: d2502dca4's body
   indexes `jobs[job as usize]` and `expect`s the job, count, run and slot (`jobs.rs:26,34,35,41`).
   Build 139's override calls
   `job.lock().expect("session owner")()` (`adapter.rs:61`); the workspace denies `as_conversions`, `expect_used`,
   and warns on `panic` and `indexing_slicing` (errors under `-D warnings`) (`Cargo.toml:145-147`, `:204`), and
   nothing may be silenced. **Pick: the
   index through `usize::try_from` and `.get(..)`, every lock `.lock().unwrap_or_else(PoisonError::into_inner)`, the
   refusal and the other invariants checked as `assert!`s under `# Panics`, the owner thread id gone with
   the CPU timing in spread.** The call-local broadcast mutex may be poisoned but has no second acquisition.
   At d2502dca4 jobs.rs:35, spread panics with “the scheduler runs the jobs” and the error.
   Callback panics unwind. Build 139 uses par_iter. The MovedSpread probe carries the checked body.
9. **The type of `CountingSchedulerFake.blocks`.** Example: main's `pub blocks: Mutex<Vec<u64>>`, "the blocks each job
   of the last run allocated" (`fixtures/fake.rs:40-41`); the draft carried it as `JobCount`, a job count. **Pick:
   `Mutex<Vec<HeapBlocks>>` with `HeapBlocks(u64)` in private test code, one per job of the last run.** Made
   (structure: one definition per concept).

10. **Queue exhaustion.** Use relaxed fetch_add when count plus all terminal claimant increments fits u32; otherwise
    use bounded claims stopping at count. Made, reading of the code (rayon/adapter.rs:66).

11. **Self-contained tests.** Accepted, D8. Owner: “crates should be self contained” and “you can just mock the fixutr”.
    Tests and probes supply local Instruments mocks. Scheduler tests its own implementations directly and exports no
    test code.

## 11. Not checked

- The use-case form (`SpreadUseCase::spread<J, T>(&self, Vec<J>, impl Fn(J) -> T + Sync)`, not object-safe and held as
  a type parameter) and the required `on_owner` are type-checked only by the stub compile; `tm check` was not run on a
  scratch skeleton for the nominal-type rule.
- The thread-per-worker property for the rayon adapter is read from the code (one `scope.spawn` per worker that loops)
  and from the locked rayon-core 1.13.0 (`ThreadPool::scope`) (`registry.rs:496-563`): `in_worker` runs the scope
  inline on a worker of the
  same pool (:507-511), injects it and blocks the calling thread on a `LockLatch` from outside any pool
  (`in_worker_cold`, :517-540), and from another pool's worker injects it and waits with `wait_until`, which runs that
  worker's own pool's jobs meanwhile (`in_worker_cross`, :543-563). The three on-owner contract rows (one, two and ten
  workers) test the inside case; tests.tsv also exercises calls from outside the pool; cross-pool waiting is read
  from Rayon.
- Where thread-bound state is kept by the callers (store, lint, project): the adversarial review lists what those sheets
  hold.
- Build 139's `jobs::run` times each job that runs off the calling thread with `thread_cpu`
  (`executor/src/bench_support.rs:3-6`, over `cpu_time::ThreadTime`) and answers the sum beside
  the values (`@2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:5` to :22), and the SDK prints it as
  `worker_cpu` (`lint/session/entry.rs:344`, `measure.rs:67`). In the rebuild the profiling adapter reads it at
  `scheduler.off_owner_job` and prints it under the same name; that the printed figure is identical is checked only by
  the
  measuring images.
- 753bddbb90's perf effect (thread spawns per shard against the pool) was never measured; no record found.
- The corpus adapter's `par_iter` on the tip runs outside any scheduler job: `Linter::lint` lists each request's corpus
  on the calling thread (`walk::listed`, `@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:42`)
  before it hands the run to the scheduler, and the ignore adapter's `listed` runs `par_iter` there
  (`core/src/outbound/corpus/adapters/ignore/adapter.rs:163-165`), so it runs on rayon's global pool, or on the caller's
  own pool when the caller is one of its workers (rayon's `in_worker`).
- The SDK's public `From<Arc<rayon::ThreadPool>> for WorkerPool` (`sdk/api.txt:2171` on the tip) puts rayon on the
  SDK's surface; left to the SDK sheet.
- Whether a per-job enter and leave on `InstrumentsOff` is free inside the rayon closure: the landing-gate line for
  `scheduler.job` measures it.

## Profiling

The spec is spec.md section 9; PATTERN.md section 9.

Takes the measuring adapter: `SpreadUseCaseImpl::new`, `WorkersToStartUseCaseImpl::new`, `factory::rayon`,
`factory::rayon_over`, `factory::sequential` (api.txt). Points: one crate-private `SchedulerPoint` enum with
`From<SchedulerPoint> for PointName`:

- `scheduler.spread` (`Spread`)
- `scheduler.run` (`Run`)
- `scheduler.job` (`Job`)
- `scheduler.off_owner_job` (`OffOwnerJob`)
- `scheduler.on_owner` (`OnOwner`)
- `scheduler.workers_to_start` (`WorkersToStart`)

Each run captures its invoking thread ID. Every callback enters Job; only callbacks on another thread also enter
OffOwnerJob, relative to that run even when nested. Scoped guards leave on return, refusal and unwind in reverse order.
Spread and both job points leave zero rows. Run records submitted jobs and supplied closures, including idle closures.

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- spread: one answer put in its slot in job order: none: per-element
- run: the atomic fetch of the next job number: none: per-element

Swappable parts injected through `new`: the pool and its adapter (rayon, rayon over a given pool, sequential).

Landing-gate lines (per-step points):

- `scheduler.job` and `scheduler.off_owner_job` (exercise an off-caller callback per file-shard, project-shard,
  admission or delivery chunk): +0.2% instructions or less
  against build 139 on fastapi and dagster,
  with InstrumentsOff.

The run-counters adapter measures off-caller job CPU at scheduler.off_owner_job. Build 139 accumulates child_cpu
internally. CHECK_SESSION live carries counts and zero clock placeholders. Only CHECK_SESSION clocks carries worker_cpu
and signed admission. Profile subtracts prep, read_parse, first, second, project and assembly from worker_cpu using
the corresponding execute and lint posting boundaries in outbound/profile/spec.md. The product and gate use
InstrumentsOff.

The edges build `SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers, instruments)` and
`WorkersToStartUseCaseImpl::new(machine, instruments).workers_to_start(asked)`; lint holds `LintEnv::Spread` and calls
`self.spread.spread(..)`. listing-diff.py drops `impl StructuralPartialEq` from the built side. ledger.tsv rows 38 and
197 give the harness's `SchedulerPort` to the benchmarks sheet.
