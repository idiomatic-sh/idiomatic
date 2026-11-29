# outbound/scheduler
STATUS: drafted (28 Nov 2026; not reviewed, not agreed). No line names a table type, so nothing here waits on the table spike.
Revised after review.md (28 Nov): `on_owner` is dropped in this build (B5), its nested-run rows kept as contract rows of
`run`; the same-layer import store -> scheduler is recorded for the owner (B10).
Adversarial review (28 Nov): the port stands, but the SDK could not name the opaque scheduler it holds (a blanket
`Arc<P>` impl is added), thread-bound worker state must be made and dropped inside one job, and row 54's divisor is the
set's active count, not the edge's (adversarial-review.md; lines changed by it end in [adv]).
Re-review (29 Nov, bead ryo-fmx3.1.13.23.4.156, review.md beside this sheet): `spread` and `workers_to_start` become use cases
(`SpreadUseCase`, `WorkersToStartUseCase`; the scheduler and the counts go in at `new`); `on_owner` is kept (M19) as a required
method every adapter and fake answers; `spread` keeps build 139's CPU clock (M33); every derive is an impl line. Lines changed
by it carry `[changed: REVIEW 29 Nov: <check>: ..]`.
System review (28 Nov): the store is opened and dropped inside each job for the scan and the cross-file run alike (project `run` takes the opener, store A2/A3 met); row 54's figure corrected to the ten-worker 7-10%; nothing in this listing changed.

Bead: ryo-fmx3.1.13.23.4.17. Revisions: MAIN = f4ae3bd802, TIP = 2a207464c, parked port branch = d2502dca4 (one commit
off the tip, `claude/wayback-u1-scheduler-port`). All reads are `git -C /workspaces/idiomatic-public-benchmark show`.

SIMPLER 29 Nov: `Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that carried them are removed from api.txt. [changed: SIMPLER 29 Nov: owner "simplify it"]

## 1. Owns
Running a set of numbered jobs on workers. One thing. The worker count is decided once at the edge and handed to the
factory; how jobs are cut (by file, by shard, by weight) is the caller's; what a worker keeps between jobs is the
worker's own closure.

## 2. On main (f4ae3bd802)
**Where.** `crates/ryo/crates/core/src/outbound/scheduler/`: 207 Rust lines without tests and fixtures
(interface 20, types 14, errors 15, factory 27, adapters 4, rayon 6 + 90, sequential 6 + 25), plus 144 lines of
fixtures behind the `fixtures` feature (contract 73, fake 67, mod 4).

**The contract, verbatim.**
```
pub trait SchedulerPort: Send + Sync + std::fmt::Debug {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:8
workers: &mut [Box<dyn FnMut(JobNumber) + Send + '_>],  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:17
count: JobCount,  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:18
) -> Result<(), SchedulerError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:19
pub struct JobCount(pub u32);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/types.rs:6
pub struct JobNumber(pub u32);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/types.rs:10
pub struct WorkerCount(pub u32);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/types.rs:14
pub enum SchedulerError {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/errors.rs:5
Unavailable {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/errors.rs:8
NoWorkers,  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/errors.rs:14
pub fn rayon(workers: WorkerCount) -> impl crate::outbound::scheduler::interface::SchedulerPort {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/factory.rs:11
pub fn rayon_over<P: AsRef<rayon::ThreadPool> + Send + Sync + 'static>(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/factory.rs:17
pub fn sequential() -> impl crate::outbound::scheduler::interface::SchedulerPort {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/factory.rs:25
```
The doc of `run`: "A worker is called by one thread at a time and keeps what it owns between jobs." Each worker is
its own boxed closure, so per-worker state is owned by that closure and no job takes a lock. But the closures are
dropped by the caller, on the caller's thread, after `run` returns: state bound to a thread (a pool share, pooled
tables) cannot live in a closure across jobs (section 5). [adv]

**Public items: 9** (`SchedulerPort`, `run`, `JobCount`, `JobNumber`, `WorkerCount`, `SchedulerError`, `rayon`,
`rayon_over`, `sequential`), plus 4 behind `fixtures` (`contract::CASES`, `contract::check`, `fake::SchedulerFake`,
`fake::CountingSchedulerFake`).

**Who implements it.** `SchedulerRayonAdapter` (every worker drains one atomic queue inside a `pool.scope`):
```
pub(crate) struct SchedulerRayonAdapter {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:22
pool.scope(|scope| {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:61
let job = next.fetch_add(1, Ordering::Relaxed);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:66
pub(crate) struct SchedulerSequentialAdapter;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/adapters/sequential/adapter.rs:9
pub struct SchedulerFake {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/fixtures/fake.rs:11
pub struct CountingSchedulerFake {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/scheduler/fixtures/fake.rs:39
```

**Who calls it (production files).** core 8 (`file_analysis/streaming/service.rs`, `file_analysis/project/service.rs`,
`file_analysis/service.rs`, `storing/service.rs`, `storing/errors.rs`, `cross_file/errors.rs`,
`inbound/use_cases/lint/use_case.rs`, `lint/errors.rs`); SDK 3 (`domain/capacity/types.rs`, `lint/composition.rs`,
`lint/types.rs`); command line 1 (`query/run/composition.rs`). The three run sites, each once per set:
```
self.scheduler.run(&mut jobs, count)?;  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/streaming/service.rs:130
self.scheduler.run(&mut workers, count)?;  @f4ae3bd802:crates/ryo/crates/core/src/application/storing/service.rs:108
.run(std::slice::from_mut(&mut job), JobCount(1))?;  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/project/service.rs:235
```
The first gives one job per file (`count` = the run's files); the third runs one job on the pool so that a language's
own parallel work (Rust's `JobSchedulingPort`) runs on the edge's pool, never a pool of its own. Main's `storing` also
writes the ordered-collect helper every caller needs (decision 2):
```
fn spread<T>(  @f4ae3bd802:crates/ryo/crates/core/src/application/storing/service.rs:81
```
Built at the edges and handed in:
```
Arc::new(scheduler::factory::rayon(workers))  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:187
Self::scheduler(Arc::new(scheduler::factory::rayon_over(pool)), workers)  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:268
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
```
id = 'scheduler-tells-its-worker-count'  @f4ae3bd802:tastemaker/rules/port-takes-no-settings/0.1.0/rule.toml:78
```

## 3. On the perf branch (2a207464c)
**Where.** Same folder, 200 lines without tests and fixtures (interface 26, types 14, errors 15, factory 22,
adapters 4, rayon 6 + 108, sequential 4 + 1); fixtures unchanged (144).

**The contract actually called.** `run` unchanged; one default method added:
```
pub trait SchedulerPort: Send + Sync + std::fmt::Debug {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:8
fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError> {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:11
self.run(&mut [Box::new(|_| job())], JobCount(1))  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:12
fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError> {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:50
if pool.current_thread_index() == Some(0) {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:53
pool.broadcast(|worker| {  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/adapters/rayon/adapter.rs:59
```
Its doc: "Runs a session operation on the same worker for every invocation on this pool." The rayon adapter runs the job
on pool thread 0 (directly when already there, by `install` on a one-thread pool, by `broadcast` otherwise; the
broadcast path `expect`s a mutex). The sequential adapter is an empty file:
```
//! The scheduler port, implemented in order on the calling thread, on one worker.  @2a207464c:crates/ryo/crates/core/src/outbound/scheduler/adapters/sequential/adapter.rs:1
```
**Public items: 9** (main's minus `sequential`, plus `on_owner`), plus the same 4 behind `fixtures`.

**Who calls it.** Only the SDK (5 files: `capacity/types.rs`, `lint/composition.rs`, `lint/types.rs`, `lint/entry.rs`,
`lint/rows.rs`) and core's `lint/errors.rs` (the error type); the command line no longer names it. Nothing calls `run`
in production. `on_owner` is called three times:
```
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
```
static SESSIONS: std::cell::RefCell<HashMap<usize, Live>> = Default::default();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:4
pub struct Batch {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:102
```
**The proof of concept bypasses the port.** It spreads its jobs with rayon directly, on whatever pool it is running
in; it lands on the edge's pool only because `on_owner` put the session on that pool's thread 0:
```
use rayon::prelude::*;  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:3
pub fn run<I, T, F>(jobs: I, work: F) -> (Vec<T>, f64)  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:5
let results: Vec<_> = jobs.into_par_iter().map(|job| {  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:12
```
Four callers, each once per set: file shards, cross-file shards, rule admission chunks, report chunks:
```
let (results, children) = jobs::run(&shards, |shard| {  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:193
let _budget = finish::PoolBudget::for_workers(shards.len());  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194
let (parts, cpu) = session::jobs::run(0..count.min(programs.len()), run_shard);  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:312
let (_, cpu) = ryo_executor::check_session::jobs::run(chunks, |chunk| {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:614
let (parts, child_cpu) = ryo_executor::check_session::jobs::run(chunks, render_chunk);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:742
```
The `f64` is CPU on threads other than the session's, summed into the bench images' printed `worker_cpu`:
```
last.worker_cpu += self.child_cpu() - previous_children;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:344
```
**Pool sizing**, in `values`, unchanged from main:
```
pub fn workers_to_start(asked: WorkersAsked, machine: MachineWorkers) -> StartedWorkers {  @2a207464c:crates/ryo/crates/values/src/domain/runs/service.rs:7
pub struct WorkersAsked(pub usize);  @2a207464c:crates/ryo/crates/values/src/domain/runs/types.rs:23
pub struct MachineWorkers(pub u32);  @2a207464c:crates/ryo/crates/values/src/domain/runs/types.rs:117
pub struct StartedWorkers(pub u32);  @2a207464c:crates/ryo/crates/values/src/domain/runs/types.rs:121
pub(crate) fn machine_workers() -> ryo_values::domain::runs::types::MachineWorkers {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/connections.rs:4
```
**Proof.** 5 test functions (rayon 2, fake 3), 7 case rows; the contract runs against the rayon adapter only. Nothing
tests `on_owner` on the tip. The core bench workload still imports `sequential`, so it does not build on the tip
(section 8).

**Two more scheduling contracts exist, on both sides unchanged** (decision 5): the benchmark crate's own port, a thread
per task, and the Rust language's crate-internal port over the caller's pool:
```
fn run_all(&self, tasks: Vec<Box<dyn FnOnce() + Send + '_>>);  @2a207464c:crates/ryo/crates/benchmark/src/outbound/scheduler/interface.rs:8
fn run(&self, jobs: &mut [Box<dyn FnMut() + Send + '_>]);  @2a207464c:crates/ryo/languages/rust/src/outbound/job_scheduling/interface.rs:8
```

**The parked branch d2502dca4** puts the four callers behind the port: `jobs::run` takes the scheduler and makes one
`run` call per set, from inside `on_owner`; the executor drops rayon; the SDK hands `engine.scheduler` down as
`Batch.scheduler`. Port unchanged.
```
pub fn run<I, T, F>(scheduler: &dyn SchedulerPort, workers: usize, jobs: Vec<I>, work: F) -> (Vec<T>, f64)  @d2502dca4:crates/ryo/crates/executor/src/check_session/jobs.rs:11
```
Bead notes (ryo-fmx3.1.13.23.1, 27 Nov 14:25 UTC): short-check PASS, receipts identical on four workspaces; quiet
pairs against landing-139 on the Tastemaker check: one worker 21.79 -> 21.71 s CPU, ten workers 32.24 -> 31.95 s, wall
12.13 -> 11.78 s, peaks within 1.3%. Within noise: going through the port costs nothing measurable.

## 4. What changed between them
| Change | Commit | Why | Lost that should not have been? |
|---|---|---|---|
| `on_owner` added (default method + rayon override) | 753bddbb90, 24 Nov, "Schedule all shard work on the supplied pool and keep session state on its owning worker" | the same commit replaced `std::thread::scope` spawns in the shard, cross-file and admission code (then under `engine/benches/vec`) with `jobs::run` over rayon's current pool; `on_owner` makes that pool the edge's and pins the thread-local session | no measurement recorded for it; no test until d2502dca4 |
| sequential adapter, its test file and `factory::sequential` deleted | 89d89c5c6c, 27 Nov (stage 2 "never-used items") | nothing on the tip called it | **yes**: a designed adapter dropped because nothing called it (owner, 27 Nov: contracts are not dead code); 2 test functions and 2 case rows went; the core bench workload broke |
| the adapter body emptied to its doc line | 551980284c, 27 Nov | follow-on clean-up | as above |
| every production `run` call gone | core's `file_analysis`, `storing`, `cross_file` deleted in stages 1 and 2 | the proof of concept replaced them and calls rayon itself | the port's one-place guarantee ("no other crate spreads jobs") is gone; the edge's pool is reached only by the implicit current-pool rule |

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)
The listing is `outbound/scheduler/api.txt`: 13 public items (12 and one blanket impl [adv]), plus 2 behind `fixtures`. On main 9 (+4), on the tip 9
(+4). Lines tagged `[main]` are main's verbatim at a new path; this part explains the rest.

**The claim it starts from.** Appendix A 3.15 (`PLAN.md:1404-1413`), "[exists, unchanged]", with `run` and
`on_owner`, and the executor's `jobs::run` going behind it as on d2502dca4. Checked: `run` is unchanged since main;
`on_owner` is the tip's (not main's) and goes (below); the claim misses that the sequential adapter is gone on the tip, that the
`jobs::run` callers need an ordered collect (written three times: main's `storing::spread`, the tip's `jobs::run`,
d2502dca4's `jobs::run`), that pool sizing sits in `values` with no home, and that two other scheduling contracts
exist. Corrected below.

- `SchedulerPort::run`: main verbatim. The port stays object-safe so the SDK can keep one `Arc<dyn SchedulerPort>`
  in `WorkerPool`; callers in the tree may still bind it as a generic (`W: SchedulerPort`, as the project sheet does).
  Its doc gains one sentence, held by a new contract row: **within one `run`, every call of one worker is on one
  thread.** Both adapters already do this (a rayon worker is one `scope.spawn` that loops; sequential is the caller's
  thread). The store needs it: its pools are thread-local and a store is made on the worker's thread
  (outbound/store sheet, section 5 and decision 3).
  The doc also states three limits, read from the same code [adv]: (a) the promise is per `run`, not across runs
  (worker k of the scan run and of the cross-file run may be different threads); (b) while a job waits on nested work
  on the same pool, rayon may run another worker's whole loop on that thread, so one thread may hold two workers'
  thread-local state at once; (c) the boxed closures are dropped by the caller on the caller's thread after `run`
  returns, so state bound to a thread (the store's pool share, whose `Drop` restores `POOL_LIMIT`; pooled tables,
  whose `Drop` returns columns to the dropping thread) is made **and dropped inside one job**, as the tip does
  (`PoolBudget` made and dropped per shard job). Callers that need it run one job per worker share. [adv]
  ```
  let _budget = finish::PoolBudget::for_workers(shards.len());  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194 [adv]
  POOL_LIMIT.with(|limit| limit.set(self.0));  @2a207464c:crates/ryo/crates/executor/src/finish.rs:182 [adv]
  ```
- `impl<P: SchedulerPort + ?Sized> SchedulerPort for Arc<P>`: `[new]` (decision 7) [adv]. The SDK's non-generic `Linter`
  must hold lint's `Sd` and `WorkerPool` a scheduler; `rayon_over` returns an opaque `impl SchedulerPort`, which no
  struct field can name on stable Rust. Main and the tip hold `Arc<dyn SchedulerPort>`, but no `impl SchedulerPort for
  Arc<..>` exists on either side (only adapters and fakes implement it), so `Sd = Arc<dyn SchedulerPort>` would not meet
  lint's `Sd: SchedulerPort`. The blanket impl forwards `run`; cost one vtable call per set. [adv]
- `SchedulerPort::on_owner`: **dropped in this build** (review B5; decision 1). Its one reason is the tip's
  thread-local lint session, which the lint draft removes (lint sheet decision 4); no crate of the tree calls it, and a
  method kept with no caller "until later" is the half-way state the owner ruled out. What it protected stays as
  contract rows of `run`: d2502dca4's three rows (a `run` called from inside a job of another `run` runs every job once
  and returns, at 1, 2 and 10 workers) move from the rayon test into the contract, so every adapter runs them, and lint
  carries the matching seam test (lint called from inside a scheduler job; lint sheet section 6). The rayon override and
  its `expect("session owner")` go with the method.
  [changed: REVIEW 29 Nov: I1, I3: superseded by MOVE 29 Nov (mechanisms.md M19): `on_owner` stays, as build 139 has it
  (`@2a207464c:crates/ryo/crates/core/src/outbound/scheduler/interface.rs:11`), but with **no default body**
  (`no-default-trait-methods`; interface-shape 0.2.0), so every implementer answers it: the rayon and rayon_over adapters
  with the tip's rayon override (`adapter.rs:50-66` at 2a207464c: pool thread 0 directly when already there, `install` on
  a one-thread pool, `broadcast` to worker 0 otherwise, the `expect("session owner")` on the broadcast mutex kept);
  sequential, `SchedulerFake` and `CountingSchedulerFake` call the job once on the calling thread; a pool that could not
  be built and `FailingSchedulerFake` answer `Unavailable` [changed: GAPS 29 Nov: gap 6: F12, was `FakeOutcome`]. d2502dca4's three rows are contract rows again under their own
  names (`run` from inside `on_owner`, 1, 2 and 10 workers), and a new row holds the doc's promise that every call of
  `on_owner` on one scheduler lands on one thread.]
- `sequential()`: restored from main with its adapter and its 2 test functions; the core bench workload needs it and
  it is the designed one-thread adapter (owner, 27 Nov: a designed contract is never dropped because nothing calls it).
- `spread`: `[changed]`, decision 2. One `run` call for a set of owned jobs, answers in job order, at most
  `WorkerCount` workers (clamped to the number of jobs, at least 1). It is d2502dca4's `jobs::run` without the CPU
  clock and main's `storing::spread` made public. The clock is the caller's (its `work` closure measures itself,
  as `jobs::run` does today with `thread_cpu`), because timing is the profile's concern, not the scheduler's.
  Its doc fixes the active count: it hands `run` exactly `min(workers, jobs.len())` closures, at least 1, so a caller
  sizing a per-worker share passes the same number (row 54; the tip's `shards.len()`). It panics on more than
  `u32::MAX` jobs, as d2502dca4 `expect`s (`jobs.rs:34`); jobs are files or shards. Callers that hold borrowed jobs
  (`&shards`, `0..count` on the tip) collect a `Vec` once per set: one allocation per set, nothing per job. [adv]
  [changed: REVIEW 29 Nov: A2, C1, C3, C6, D3: `spread` is the use case `ryo_scheduler::inbound::use_cases::spread::interface::SpreadUseCase::spread(&self,
  Vec<J>, impl Fn(J) -> T + Sync) -> Result<Spread<T>, SchedulerError>`, built by `SpreadUseCaseImpl::new(Arc<dyn
  SchedulerPort>, WorkerCount)` at the edge. A free function over a port took two long-lived collaborators per call
  (C1, C3), was neither a use case, a port nor a factory (A2), and was a concrete implementation named by lint (C6).
  Decision 2's pick stands: public, here, named `spread`. The body is d2502dca4's `jobs::run`
  (`@d2502dca4:crates/ryo/crates/executor/src/check_session/jobs.rs:11`) with build 139's clock (M33): a job on a
  thread other than the caller's reads `cpu_time::ThreadTime` before and after, as `thread_cpu`
  (`executor/src/bench_support.rs:3-6` at 2a207464c), and the sum is `Spread.child_cpu`; the refusal is answered, not
  `expect`ed. The text above on the clock being the caller's is superseded.]
- `WorkersAsked`, `workers_to_start`: `[changed]`, moved from `values` (which dissolves), decision 3.
  `MachineWorkers` and `StartedWorkers` fold into `WorkerCount`: three newtypes of one `u32` worker count become one.
  The edge reads the machine (`std::thread::available_parallelism`, the SDK's `machine_workers`) and passes it in;
  the scheduler does no I/O.
  [changed: REVIEW 29 Nov: A2, A6, C1: `workers_to_start` is the use case `ryo_scheduler::inbound::use_cases::workers_to_start::interface::WorkersToStartUseCase::
  workers_to_start(&self, WorkersAsked) -> WorkerCount`, built by `WorkersToStartUseCaseImpl::new(machine: WorkerCount)`;
  the body is `values` `runs/service.rs:7-12` at 2a207464c, unchanged. It was listed under FACTORIES, but it builds no
  adapter (A6).]
- Fixtures: `SchedulerFake` and `CountingSchedulerFake` stay public behind the feature (other crates' tests use
  them). `contract::{CASES, check}` become `#[cfg(test)]` private: on both sides only the crate's own adapter tests
  call them.
- Placement inside the crate (nu-hex): `src/outbound/scheduler/{interface, types, errors, factory, adapters/{rayon,
  sequential}, fixtures}` as on main; `spread` in `src/application/spread`; `workers_to_start` and `WorkersAsked` in
  `src/domain/workers`. `lib.rs` re-exports flat (`ryo_scheduler::SchedulerPort`), the form the store and project
  sheets already name.
  [changed: REVIEW 29 Nov: D2, D3: `src/outbound/scheduler/` as on main (with `adapters/rayon_over`); the two use cases in
  `src/inbound/use_cases/{spread, workers_to_start}/` (section 5t Files). No `application/` or `domain/` directory.]

**Types other sheets name from here.** `ryo_scheduler::WorkerCount` (outbound/store: `Store::for_workers`),
`ryo_scheduler::SchedulerPort` (application/project: `CrossFileUseCaseImpl<L, W: SchedulerPort>`), `SchedulerError`
(project's `CrossFileError::WorkersFailed` wraps it; lint's errors), and `Arc<dyn ryo_scheduler::SchedulerPort>` as the
SDK's one concrete `Sd` through the blanket impl (decision 7) [adv]. [changed: REVIEW 29 Nov: A3: the use cases `SpreadUseCase` (lint, held through `LintEnv`) and `WorkersToStartUseCase` (the SDK's and the command line's compositions); no blanket impl (decision 7 as accepted)] Not redefined anywhere else in the drafts:
`check-types.py` over the folder is the check.

### 5t. Tastemaker (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-rules.md that reach this crate (`crate-scheduler`, `nu-hex-scheduler`, `idiomatic-rust`; tm-entries.md):
rows V65 and V67 (scheduler's part) FIXED.

- **Factories named for their adapters, never flat** (V65, V67): `ryo_scheduler::outbound::scheduler::factory::rayon(WorkerCount)` builds `SchedulerRayonAdapter`,
  `ryo_scheduler::outbound::scheduler::factory::rayon_over(pool)` builds `SchedulerRayonOverAdapter` (its own adapter directory `adapters/rayon_over/`: a pool the caller
  owns, which Tastemaker hands in its composition now that the SDK's `From<Arc<ThreadPool>>` goes, SDK V69), `ryo_scheduler::outbound::scheduler::factory::sequential()`
  builds `SchedulerSequentialAdapter`. All three pub(crate) adapters; the factories return `impl SchedulerPort`.
- `impl SchedulerPort for Arc<P>` goes (`no-sync-in-public-api`): a holder of `Arc<dyn SchedulerPort>` calls through it by deref.
- `SchedulerError::Unavailable.reason: SchedulerFailure` (errors too, owner).
- The fakes sit at the port's `fixtures/fake.rs` (`nu-hex/core-fakes`); `CountingSchedulerFake.blocks` counts in `JobCount`, and
  `SchedulerFake` (runs) and `FailingSchedulerFake` (fails) replace `fails: bool` [changed: GAPS 29 Nov: gap 6: F12, was `FakeOutcome`].

**Files (TM 28 Nov; REVIEW 29 Nov: D2, D3).**
- `src/lib.rs`: `pub mod inbound; pub mod outbound; #[cfg(test)] mod cases;` and the flat `pub use` of `SchedulerPort`, `JobCount`, `JobNumber`, `WorkerCount`,
  `SchedulerFailure`, `SchedulerError`, `Spread`, `ChildCpu`, `WorkersAsked` (use cases, their `Impl`s, factories and fakes stay at their module paths). [changed: REVIEW 29 Nov: D2: was `pub mod application` and two free functions]
- `src/cases.rs` (`#[cfg(test)]`): the case harness, copied (moves.tsv).
- `src/outbound/scheduler.rs`, `scheduler/interface.rs` (`SchedulerPort`), `scheduler/types.rs` (`JobCount`, `JobNumber`, `WorkerCount`, `WorkersAsked`,
  `SchedulerFailure`), `scheduler/errors.rs` (`SchedulerError`), `scheduler/factory.rs` (`rayon`, `rayon_over`, `sequential`), `scheduler/adapters.rs`,
  `scheduler/adapters/{rayon,rayon_over,sequential}/adapter.rs` + `adapter_test.rs`, `scheduler/fixtures/fake.rs` (`SchedulerFake`, `CountingSchedulerFake`,
  `FailingSchedulerFake`), `scheduler/fixtures/contract.rs`. [changed: GAPS 29 Nov: gap 6: SIMPLER 29 Nov (the trait reads no clock: ChildCpu, Spread.child_cpu, the private thread_cpu and cpu-time left the crate) and FLAGS 29 Nov F12 (two fakes, no FakeOutcome), as api.txt; was `FakeOutcome` in fake.rs]
- `src/inbound.rs` (`pub mod use_cases;`), `src/inbound/use_cases.rs` (`pub mod spread; pub mod workers_to_start;`).
- `src/inbound/use_cases/spread.rs` (`mod` lines), `spread/interface.rs` (`SpreadUseCase`), `spread/types.rs` (`Spread`), `spread/use_case.rs`
  (`SpreadUseCaseImpl`, its `impl SpreadUseCase`; each job entered as `scheduler.job`, no CPU read) [changed: GAPS 29 Nov: gap 6: SIMPLER 29 Nov (the trait reads no clock: ChildCpu, Spread.child_cpu, the private thread_cpu and cpu-time left the crate) and FLAGS 29 Nov F12 (two fakes, no FakeOutcome), as api.txt; was `ChildCpu` in types.rs and "the jobs' CPU read through the kit's RunCounters slot, O8"] [changed: RECHECK 29 Nov: N48, N53: was "the private `thread_cpu` clock"], `spread/use_case_test.rs`.
- `SchedulerPoint` in `scheduler/types.rs`; `tests/points.rs` (`scheduler_enters_every_point`)  [new: RECHECK 29 Nov: D2: the PROFILING 29 Nov files (moves.tsv row 60) on this list] [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: the `src/outbound/run_clock*` files (`InstrumentsRunCountersAdapter`, `thread_cpu()`) and `GateKit` left; the run_clock row is outbound/profile's [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
- `src/inbound/use_cases/workers_to_start.rs` (`mod` lines), `workers_to_start/interface.rs` (`WorkersToStartUseCase`), `workers_to_start/types.rs` (`WorkersAsked`),
  `workers_to_start/use_case.rs` (`WorkersToStartUseCaseImpl`), `workers_to_start/use_case_test.rs`.
  [changed: REVIEW 29 Nov: A2, D3: was `src/application/jobs/service.rs` holding the free `spread` and `workers_to_start`; `WorkersAsked` left `scheduler/types.rs`]
- Tastemaker entries this crate relies on, drafted here for tm-entries.md (REVIEW 29 Nov: E4; the edit there is the reconcile pass's):
  `{ alias = "one-place-spreads-jobs", rule = "idiomatic.arch/client-at-adapter", include = ["crates/{domain,application,outbound,inbound,edges}/**/src/**/*.rs"], exclude = ["**/fixtures/**", "**/*_test.rs"], params = { libraries = ["rayon::*"] }, description = "Only an adapter names rayon: jobs are spread through ryo_scheduler's port (the scheduler's two rayon adapters; no engine crate spreads jobs itself)." }`
  (intent: summary promise 6; globs: every engine crate's source; a non-adapter `use rayon` is the finding), and `idiomatic-sh-ryo-scheduler/fixtures` added to
  `test-only-features`' `features` (intent: `CountingSchedulerFake` and its `dhat` never in a release image, gate G4; glob `crates/**/Cargo.toml`).

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 23 before, 23 after (0 USE CASES, 11 PORTS, 12 FACTORIES). 0 lines are listed private, each with its reason. PORTS: `SchedulerPort` stays here: project and lint use it, two unrelated crates (and the SDK), so it is not moved to one of them. `spread`, the free call over the port that execute, lint and the store use, goes with it. FACTORIES: the three adapter factories, `workers_to_start` (the edges size the pool with it) and the two fakes behind `fixtures` (a caller's test injects them). Nothing goes private. [changed: REVIEW 29 Nov: A1, A2, A6: USE CASES `SpreadUseCase` (with `Spread`, `ChildCpu`) and `WorkersToStartUseCase` (with `WorkersAsked`); PORTS `SchedulerPort` (`run`, `on_owner`) and its five types; FACTORIES the two use cases' `Impl::new`, the three adapter factories and the two fakes. The free `spread` and `workers_to_start` are listed gone under NO LONGER PUBLIC. Every derive and trait impl the built crate has is an impl line (A7).]

## 6. Proof it brings
| Test | Source | Fate |
|---|---|---|
| rayon `succeeds`, `refuses` (3 rows) | main and tip `adapters/rayon/adapter_test.rs` | carried |
| sequential `succeeds`, `refuses` (2 rows) | main `adapters/sequential/adapter_test.rs` | carried (restored-main) |
| fake `succeeds`, `refuses`, `fails` (4 rows) | main and tip `fixtures/fake_test.rs` | carried |
| contract (2 rows, peak <= workers) against rayon and sequential | main `fixtures/contract.rs` | carried |
| `run_from_inside_on_owner_runs_every_job_once_over_{one,two,ten}_workers` | d2502dca4 rayon test | restated as contract rows of `run` (a `run` from inside a job of another `run`), since `on_owner` goes (review B5) [changed: REVIEW 29 Nov: I3: contract rows under d2502dca4's own names, a `run` from inside `on_owner`, since `on_owner` stays (M19); every adapter and fake runs them] |
| every call of `on_owner` on one scheduler lands on one thread | none (the tip's doc, `interface.rs:9-10`) | **missing**: new contract row (REVIEW 29 Nov: I3) |
| `on_owner` over a pool that could not be built, and over `FailingSchedulerFake`, answers `Unavailable` [changed: GAPS 29 Nov: gap 6: F12, was `FakeOutcome`] | none | **missing**: new rows in the rayon adapter's and the fake's `refuses` (REVIEW 29 Nov: I3) |
| `a_set_of_jobs_is_one_port_call_and_answers_in_admission_order`, `an_empty_set_is_one_call_with_no_jobs` | d2502dca4 `jobs.rs` | restated as `spread` tests (REVIEW 29 Nov: in `spread/use_case_test.rs`, through `SpreadUseCaseImpl` over a recording fake port) |
| jobs run on the calling thread add nothing to `child_cpu`; a job on another thread adds its own thread CPU | build 139 `jobs.rs:13-15` | **missing**: new `spread` row (REVIEW 29 Nov: G2, M33) |
| a worker stays on one thread for the whole run | none | **missing**: new contract row |
| `workers_to_start` `succeeds` (3 rows: `none_asked_starts_the_machines`, `fewer_than_the_machine_starts_what_was_asked`, `more_than_the_machine_starts_the_machines`) | main and tip `values/src/domain/runs/service_test.rs` | carried, moves with the function (`MachineWorkers`/`StartedWorkers` read as `WorkerCount`) [adv] |
| `Arc<dyn SchedulerPort>` runs every job once (the contract's 2 rows over `Arc::new(rayon(..))`) | none | **missing**: new contract case for the blanket impl [adv] [changed: REVIEW 29 Nov: no blanket impl (decision 7 as accepted): the rows over `&*Arc<dyn SchedulerPort>` called by deref] |
| no crate but this one names `rayon::` to spread jobs | none | **missing**: a check (section 9) |

Planted bugs the rows catch: a job run twice or skipped (every_job_runs_once); more jobs at once than workers (peak);
a worker moved between threads mid-run (new row); a deadlock when `run` is called from inside a job (d2502dca4 rows,
restated); `spread` answers out of order (restated). REVIEW 29 Nov: `on_owner` moved off its thread between calls (new row);
the session CPU counted as `child_cpu` (new `spread` row).

## 7. Perf gains it carries
Rows of `perf-gains.tsv` whose crate column names the scheduler:

| Row | Gain | State | What in the draft keeps it |
|---|---|---|---|
| 54 | per-worker memory budget `PoolBudget::for_workers`, ten workers, peak down 7 to 10% (fastapi 997 -> 933 MiB, dagster 3,140 -> 2,829; SYS 28 Nov: the one-worker 1,257.5 -> 480.1 MiB is row 7's) | live | `WorkerCount` is the one count type, given by the edge to both `rayon(WorkerCount)` and the store's `Store::for_workers(WorkerCount)`; the port never tells it (rule `port-takes-no-settings`). The tip divides by the set's active shard count, `shards.len()` = `count.min(jobs.len())` (`worker.rs:127`, `:194`), set and restored inside each shard job. Under the draft the divisor must stay that active count (what `spread` hands `run`), and the share is made and dropped inside the job (section 5, limit (c)). The store and SDK drafts divide once by the edge's pool count (`Stores::new(WorkerCount)` in `Linter::new`): a call with fewer files than workers then gets a smaller share than the tip gave, more pool misses; not what was measured (adversarial-review A3; store sheet must change). [adv] |
| 13 | many workers sharing a frozen prepared set: ten cores fastapi 3.619 -> 1.380 CPU-s, 838 -> 387 MiB | parked:89d13a19e | `run`'s closures borrow (`+ '_`), so every worker can read one frozen `Programs`/`Screens`/`FrozenSymbols` by reference with no `Arc` or copy; jobs are `Send`, shared state must be `Sync`. The gain itself lands in programs, symbols and screen; the scheduler only must not force owned or `'static` jobs. |

Related, not in the crate column: row 37 (pools for columns and tables, -14 to -17%) relies on the same
thread-per-worker property, now a contract row, and on tables being dropped inside the job that made them, never by
a closure the caller drops (section 5, limit (c)). [adv] d2502dca4 (port in the path) measured within noise (section 3), so
the port has no cost to defend; the scheduler's own cost at ten workers was never isolated (review-performance,
"the scheduler's own cost: not measured").

**Would have landed inside this crate alone under the draft:** d2502dca4's whole change (the executor's jobs behind
the port) reduces to callers calling `spread`, and any later change to how a set is handed out (the two mutexes per
job, a chunked queue, slot layout) is inside `spread` or an adapter. 753bddbb90's first half (stop spawning threads
per shard; use the edge's pool) would have been unnecessary: callers already spread on the edge's pool.
**Would still have crossed:** none of 753bddbb90's second half (the session pinned to a thread) survives: under the
lint draft the session is not thread-local, so nothing needs pinning (review B5); row 54 touches the store and the edge (the scheduler only supplies the type);
row 13 crosses programs, symbols and screen (frozen shared state), not the scheduler. The ten-worker wall bar is
decided before the first file is read (PLAN 10.5): programs', not this crate's.

## 8. Benchmarks that cover it
| Benchmark | Today (tip) | After the draft |
|---|---|---|
| core `performance` bench, scheduler workload: builds a pool and runs 64 jobs on `rayon`, `rayon_over`, `sequential` | imports the three factories (quoted below the table) — **does not build on the tip** (`sequential` gone; also found by bead ryo-fmx3.1.13.23.1) | moves with the crate (`benches/performance/scheduler/bench.rs`, path only), imports `ryo_scheduler::{rayon, rayon_over, sequential}`; builds again because `sequential` is restored |
| Ruff, Clippy, Oxlint linter benchmarks (`languages/*/benchmarks/linters/*/composition/measure.rs`) | build the engine through `benchmark`'s `EngineLocalAdapter::pool()`, a rayon pool sized by `RAYON_NUM_THREADS`, handed to `WorkerPool::from(Arc<rayon::ThreadPool>)`, which calls `rayon_over`; their verification shards run on the benchmark crate's own port (`benchmark::outbound::scheduler::factory::threads()`) | unchanged: the SDK's composition calls `ryo_scheduler::rayon_over`; ten-worker figures still come from the pool the benchmark builds. The benchmark's own port is the benchmarks sheet's (decision 5) |
| Tastemaker check, one and ten workers (the bar row; `gates.tsv` ten-worker columns) | the session on thread 0 by `on_owner`; shards by `jobs::run` over rayon; `worker_cpu` printed from `jobs::run`'s `f64` | no `on_owner` (the lint call runs on the caller's thread); shards by `spread`; `worker_cpu` kept by the caller's `work` closure timing itself (threads other than the caller's), as `jobs::run` does now. d2502dca4 is the measured proof that the port route holds the bar cells; the route without `on_owner` is not measured (section 11). The printed split moves: the tip's session thread was pool thread 0 and took jobs (its share counted as session CPU); a caller outside the pool takes none, so all job CPU becomes `worker_cpu`. Total CPU is the comparable figure. [adv] [changed: REVIEW 29 Nov: G2: superseded by MOVE 29 Nov: the session stays on pool thread 0 through `on_owner` (M19) and `spread` answers `child_cpu` from build 139's clock (M33), so the printed `worker_cpu` split is build 139's; nothing moves] |

The workload's import, the same line on both sides:
```
use ryo_core::outbound::scheduler::factory::{rayon, rayon_over, sequential};  @2a207464c:crates/ryo/crates/core/benches/performance/scheduler/bench.rs:8
use ryo_core::outbound::scheduler::factory::{rayon, rayon_over, sequential};  @f4ae3bd802:crates/ryo/crates/core/benches/performance/scheduler/bench.rs:8
Ok(WorkerPool::from(std::sync::Arc::new(  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/adapter.rs:82
Arc::new(benchmark::outbound::scheduler::factory::threads()),  @2a207464c:crates/ryo/languages/python/benchmarks/linters/ruff/composition/measure.rs:168
```
No benchmark names `JobCount`, `JobNumber` or `SchedulerError` outside the core workload.

## 9. Checks
IMPORTS: measure
[changed: PROFILING 29 Nov: IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments` (profiling-beads/; PATTERN.md section 9)]
CROSSED: per file
- **Directions.** Imports no Ryo crate (outbound may import domain; it needs none). Outside crates:
  `rayon` (adapter), `thiserror` (error); `dhat` only behind `fixtures` (`CountingSchedulerFake`). [changed: REVIEW 29 Nov: D5: and `cpu-time` (`spread`'s off-thread clock, M33; build 139's executor dependency, `cpu-time = "=1.0.0"`)] [changed: RECHECK 29 Nov: D5, N53: imports `measure` only (the IMPORTS line); `cpu-time` is named only by the outbound adapter `ThreadCpuClock` (O8), `spread` reads the clock through its kit] [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: no `cpu-time` here; `InstrumentsRunCountersAdapter` is ryo_profile's Imported by: [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  outbound/store (`WorkerCount`), application/project (`SchedulerPort`), inbound/lint, the SDK and the command line.
  The store edge is outbound importing outbound, which PLAN section 4 does not allow and check-graph.py's MAY does
  (review B10; decision 6).
- **How often.** `run` (and `spread`) once per set of jobs: per request phase. The job closure is called once per job:
  per file on main (one job per file), per shard on the tip; never per row or cell. That one indirect call per job is
  the only `dyn` crossing (decision 4).
- **Layout words.** None in any signature.
- **Settings.** The port takes and gives no setting: `port-takes-no-settings` and its scenario
  `scheduler-tells-its-worker-count` hold it as written. The count goes to the factory.
- **One place spreads jobs.** No check holds it today (the tip's executor imports `rayon::prelude`). Cheapest
  enforcement: Cargo, by `rayon` appearing only in this crate's manifest among Ryo's engine crates (the corpus
  adapter's `par_iter` at `core/src/outbound/corpus/adapters/ignore/adapter.rs:163` and the Rust language's
  `JobSchedulingPort` adapter are the two other `rayon` users; both run on the caller's pool, inside a scheduler job).
- **Tastemaker.** New: `crate-scheduler`, `nu-hex-scheduler` entries (per Appendix A section 2, point 5). [changed: REVIEW 29 Nov: E4: and `one-place-spreads-jobs` with the `test-only-features` line for this crate's `fixtures`, drafted in section 5t]

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)
1. **`on_owner`: settled by review B5, dropped in this build.** Example: `SESSIONS` is a `thread_local!`
   (`session/entry.rs:4`) holding a `Batch` with `Rc`s, and three SDK calls run every round through `on_owner`
   (`entry.rs:62`, `:86`, `rows.rs:62`). Main had no such method; it ran single jobs through `run(.., JobCount(1))`
   (`project/service.rs:235`) with no thread promise. The lint draft removes the thread-local and never calls it (lint
   sheet decision 4), so keeping it would be a method with no caller "until later". What we get: one method less; the
   nested-run case it covered stays tested as contract rows of `run` and as a lint seam test. (My first pick was to
   keep it for the first build; the review's resolution replaces it.)
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M19): `on_owner` stays: lint reaches its thread-local session on the pool's owner thread, as build 139 does (inbound/lint decision 4). The pick above is withdrawn.]
2. **`spread` in the scheduler, public?** Example: the same 20-line ordered collect exists as main's
   `storing::spread` (`service.rs:81`), the tip's `jobs::run` and d2502dca4's `jobs::run`, called from four places
   (file shards, cross-file shards, admission chunks, report chunks). Why: one definition per concept, and a change
   to how a set is handed out then lands here alone (aim 3). Cost: one more public item and a bare `Vec` in a public
   signature (scoper section 2 asks for nominal types in interface modules; `spread` is a service function, not a
   port method). **My pick: yes, public, in `src/application/spread`.**
   Accepted 29 Nov (owner: accept all picks for now): the "run these jobs, collect answers in order" helper lives here, public, as `spread`.
   [changed: REVIEW 29 Nov: A2, C1: the pick stands; its surface is the use case `SpreadUseCase::spread` (scheduler and worker count at `new`), since the only public contracts are use cases]
3. **Pool sizing moves here from `values`?** Example: `workers_to_start(asked: WorkersAsked, machine:
   MachineWorkers) -> StartedWorkers` (`values/src/domain/runs/service.rs:7`), called by the SDK's composition and
   the command line; `MachineWorkers`, `StartedWorkers` and the scheduler's `WorkerCount` are three `u32` newtypes for
   one count. Why: `values` dissolves and every item needs a home by concept; how many workers run jobs is this
   crate's concept. What we get: one count type; the edge's sizing in the crate whose factory takes it. **My pick:
   move; fold both into `WorkerCount`.**
   Accepted 29 Nov (owner: accept all picks for now): `workers_to_start` moves here, and the three worker-count types fold into `WorkerCount`.
   [changed: REVIEW 29 Nov: A2, A6: the pick stands; its surface is the use case `WorkersToStartUseCase` (the machine's count at `new`)]
4. **Jobs stay `Box<dyn FnMut(JobNumber)>`?** Example: `run`'s first parameter on both sides (`interface.rs:17`).
   The owner's rule asks hot paths to fix the implementation's type at compile time. A generic `run<W: FnMut(JobNumber)
   + Send>(&self, workers: &mut [W], ..)` makes the port not object-safe, so the SDK's public `WorkerPool(Arc<dyn
   SchedulerPort>, WorkerCount)` would need a type parameter or an enum of adapters. The `dyn` here is one indirect
   call per job (per file at most), and d2502dca4 measured the whole route within noise. **My pick: keep main's
   signature; callers bind the port as a generic where they can.**
   Accepted 29 Nov (owner: accept all picks for now): jobs stay boxed closures.
5. **The two other scheduling contracts.** Example: the benchmark crate's `SchedulerPort::run_all` (a thread per task,
   because "one that waits for another's result must be given its own worker", `benchmark/.../interface.rs:5`) and
   the Rust language's `pub(crate) JobSchedulingPort` (runs on the caller's pool, `job_scheduling/interface.rs:8`).
   Why: three definitions of "run these jobs" look like one concept. They are not the same contract: `run_all` must
   give each task its own thread (a bounded pool would deadlock its waiting tasks), and a language may import only
   `outbound/language`, so it cannot name this crate. **My pick: leave both where they are; the benchmarks sheet and
   the languages sheet carry them; the ledger records them as not this sheet's.** A third, in another product, is
   Tastemaker's own one-job port (named so nothing is lost; not Ryo's tree): [adv]
   ```
   fn run(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), SchedulerError>;  @2a207464c:crates/tastemaker/crates/core/src/outbound/scheduler/interface.rs:10 [adv]
   ```
   Accepted 29 Nov (owner: accept all picks for now): the benchmark crate's and the Rust language's "run these jobs" contracts stay where they are.

6. **Same-layer imports (review B10; the owner decides).** Example: outbound/store names `ryo_scheduler::WorkerCount`
   (`Stores::new(WorkerCount)`, perf row 54): outbound importing outbound, which PLAN section 4 does not list and
   check-graph.py's MAY allows. Why: the store sizes its pools by the worker count the edge decided; the alternative is
   the store taking a bare number, or `WorkerCount` living in a domain crate. What we get by ratifying: the store keeps
   the scheduler's one count type; the scheduler imports nothing, so no cycle is possible. **The review leaves this to
   you: ratify "same-layer imports allowed when acyclic" in PLAN 4, or remove each edge. This draft is written as if
   ratified; if not, `WorkerCount` moves to a domain crate both may import (needs store: the import line).**
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (the store imports `WorkerCount` from here), written into the plan.

7. **How the SDK names the scheduler it holds (adversarial review A1).** [adv] Example: the SDK draft's `Linter` holds
   `LintUseCaseImpl<.., Sd, ..>` and `WorkerPool` "one concrete scheduler, `rayon_over(..)`" (sdk sheet.md:184-187);
   `rayon_over` returns `impl SchedulerPort`, which a struct field cannot name on stable Rust, and `Arc<dyn
   SchedulerPort>` does not implement `SchedulerPort` on either side. Options: (a) `impl<P: SchedulerPort + ?Sized>
   SchedulerPort for Arc<P>` here, the SDK keeps main's `WorkerPool(Arc<dyn SchedulerPort>, WorkerCount)` and binds
   `Sd = Arc<dyn SchedulerPort>`: one vtable call per set more, adapters stay private, one item added; (b) a named
   `pub struct ryo_scheduler::RayonScheduler` (private fields) returned by `rayon` and `rayon_over`: no `dyn` at all,
   but the adapter's type becomes public and the factory rule (factories return `impl Port`) bends. **My pick: (a)**,
   drafted in api.txt; the per-set hop is unmeasurable beside a set's work (d2502dca4 measured the whole `dyn` route
   within noise).
   Accepted 29 Nov (owner: accept all picks for now): the SDK holds the scheduler as `Arc<dyn SchedulerPort>`; no blanket `Arc<P>` impl, a holder passes `&*pool`.
   [changed: REVIEW 29 Nov: C1: `SpreadUseCaseImpl::new` takes the `Arc<dyn SchedulerPort>` itself, so no caller passes `&*pool` to `spread`]

## 11. Not checked
- The Tastemaker check without `on_owner` (lint called on the caller's thread, shards through `spread`): d2502dca4
  measured the port route with `on_owner` still in it; the route without it is not measured. The lint sheet's done-when
  for row 10 measures the check on the draft, which covers it. MOOT 29 Nov: mechanisms.md M19 keeps `on_owner`, so the route without it is not built. [changed: MOOT 29 Nov]
- Nothing was compiled or run. `spread`'s signature (`&(impl SchedulerPort + ?Sized)`, `Vec<J>`) is not type-checked, [changed: REVIEW 29 Nov: I5: the use-case form (`SpreadUseCase::spread<J, T>(&self, Vec<J>, impl Fn(J) -> T + Sync)`, not object-safe and held as a type parameter) and the required `on_owner` are not type-checked either: the last stub-compile.md result predates them; the reconcile pass compiles them]
  and `tm check` was not run on a scratch skeleton for the nominal-type rule.
- The thread-per-worker property for the rayon adapter is read from the code (one `scope.spawn` per worker that loops),
  not tested. From rayon-core's documented behaviour (not in this repository): `ThreadPool::scope` from a thread outside
  the pool blocks that thread and runs nothing on it; from inside the pool the calling thread takes part and, while
  it waits, may steal another worker's loop (section 5, limit (b)); from inside another pool's job it blocks that
  worker in a cross-pool wait. None of the three is tested. [adv] FACT 29 Nov: read in the locked rayon-core 1.13.0 (`registry.rs:496-563`): `in_worker` runs the scope inline on a worker of the same pool (:507-511), injects it and blocks the calling thread on a `LockLatch` from outside any pool (`in_worker_cold`, :517-540), and from another pool's worker injects it and waits with `wait_until`, which runs that worker's own pool's jobs meanwhile (`in_worker_cross`, :543-563). The three on-owner contract rows (tests.tsv:14-16, one, two and ten workers) test the inside case. [changed: FACT 29 Nov: was "read from documented behaviour"]
- Where thread-bound state is kept by the callers (store, lint, project): adversarial-review.md lists the changes
  those sheets need; not edited here. [adv]
- That the `CountingSchedulerFake` has a caller after the build: on the tip its only caller (`lint/fixtures/measures.rs`)
  is gone; kept as main's designed proof, not verified as needed.
- The CPU split printed by the bench images (`worker_cpu`): that moving the clock into the callers' closures keeps the
  printed figure identical was not checked; d2502dca4 kept it in `jobs.rs`. FACT 29 Nov: checked: build 139's `jobs::run` times each job that runs off the calling thread with `thread_cpu` and answers the sum beside the values (`@2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:5` to :22), and the SDK prints it as `worker_cpu` (`lint/session/entry.rs:344`, `measure.rs:67`); moving the clock to the callers would change who times it. So `spread` answers `Spread { values, child_cpu }` as `jobs::run` does (mechanisms.md M33, the same helper; listing changed). [changed: FACT 29 Nov: was "not checked"]
- Where the case harness `cases::Case` (copied per crate in core, the command line, benchmark, benchmark_contracts)
  lives for this crate's private contract rows.
- 753bddbb90's perf effect (thread spawns per shard against the pool) was never measured; I found no record.
- Whether the corpus adapter's `par_iter` runs inside a scheduler job on the tip (that is, on the edge's pool) or on
  rayon's global pool. FACT 29 Nov: outside any scheduler job: `Linter::lint` lists each request's corpus on the calling thread (`walk::listed`, `@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:42`) before it hands the run to the scheduler, and the ignore adapter's `listed` runs `par_iter` there (`core/src/outbound/corpus/adapters/ignore/adapter.rs:163-165`), so it runs on rayon's global pool, or on the caller's own pool when the caller is one of its workers (rayon's `in_worker`). [changed: FACT 29 Nov: was "not checked"]
- The SDK's public `From<Arc<rayon::ThreadPool>> for WorkerPool` (`sdk/api.txt:2171` on the tip) puts rayon on the
  SDK's surface; left to the SDK sheet.

## RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; the other crates' re-reviews, reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds; the listing (api.txt) carries each change in a `[changed: RECONCILE 29 Nov: ..]` tag.

- lint holds `LintEnv::Spread` and calls `self.spread.spread(..)`; the edges build `SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers)` and `WorkersToStartUseCaseImpl::new(machine).workers_to_start(asked)` (items 1-3). tm-entries.md: `one-place-spreads-jobs` placed, `test-only-features` lists `idiomatic-sh-ryo-scheduler/fixtures`. listing-diff.py drops `impl StructuralPartialEq` from the built side. ledger.tsv rows 38 and 197 give the harness's `SchedulerPort` to the benchmarks sheet; tm-violations.md says `on_owner` keeps its method without the default.

## PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166.16; locked spec profiling-beads/16-scheduler.md; PATTERN.md section 9)

Takes the kit: `SpreadUseCaseImpl::new`, `WorkersToStartUseCaseImpl::new`, `factory::rayon`, `factory::rayon_over`, `factory::sequential` (api.txt, each line tagged `[changed: PROFILING 29 Nov: ..]`). Points: one `<Crate>Point` enum on the listing with `From<..> for PointName`:
- `scheduler.spread` (`Spread`)
- `scheduler.run` (`Run`)
- `scheduler.job` (`Job`)
- `scheduler.on_owner` (`OnOwner`)
- `scheduler.workers_to_start` (`WorkersToStart`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):
- spread: one answer put in its slot in job order: none: per-element
- run: the atomic fetch of the next job number: none: per-element

Swappable parts injected through `new`: the pool and its adapter (rayon, rayon over a given pool, sequential).

Landing-gate lines (per-step points):
- `scheduler.job` (per job, at most per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]

[changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8]: the scheduler holds no real tool. `InstrumentsRunCountersAdapter`, `thread_cpu()` and `GateKit` leave (the first two to `ryo_profile`, outbound/profile; `GateKit` is withdrawn: the product and every gate image compose `InstrumentsOff`). `spread` still reads `child_cpu` through its kit's RunCounters slot: `ChildCpu(0.0)` with `InstrumentsOff`, a reading in the measuring images (profiling.md 1.7). Its off-thread test composes `TickingRunCounters` (domain/measure fixtures). Superseded text follows. [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
O8 (decided 29 Nov by the coordinator): the kit's ninth slot, RunCounters, is how build 139's printed clocks survive. This crate holds its real adapter, `InstrumentsRunCountersAdapter` (an outbound adapter over `cpu_time::ThreadTime`, the clock `spread`'s `child_cpu` already read, M33), its factory `ryo_scheduler::outbound::run_clock::factory::thread_cpu()`, and the alias `ryo_scheduler::GateKit` (every slot Off but RunCounters), which every edge composes in the product and gate images. `spread` itself reads `child_cpu` through its kit. [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
