# Build outbound/scheduler

BEAD: ryo-fmx3.1.13.23.5.19            WORKTREE: /workspaces/ryo-build/scheduler
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-scheduler      (package idiomatic-sh-ryo-scheduler, library ryo_scheduler)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. OUTDIR = the image directory of
/workspaces/ryo-poc-evidence/next/build/one-engine/scripts/build.sh for the branch head under test.

## What you are building

The scheduler runs a set of numbered jobs on a fixed number of worker threads. The edge decides how many workers once;
the caller decides how jobs are cut (by file, by shard); each worker keeps its own state between jobs. It declares the
port `SchedulerPort` (`run`, and `on_owner`, which runs a job on the pool's owner thread so lint reaches its thread-local
session, build 139's mechanism M19), held by lint, project and the SDK as `Arc<dyn SchedulerPort>`. It offers two use
cases: `SpreadUseCase` (run a set of jobs through the port, answers in job order: build 139's `jobs::run`) and
`WorkersToStartUseCase` (how many workers to start). An edge builds the port with `factory::rayon`, `rayon_over` or
`sequential`, and each use case with its `Impl::new`, handing each the measuring adapter `I: Instruments`. The crate reads
no clock: build 139's `worker_cpu` is `ryo_profile::RunCounterInstruments`' reading at the `scheduler.job` point.

## Success: the crate passes when every row holds

Bar rule for every cell below (gate-outcome.md "The rule"; BUILD.md Success): `median(new) <= median(build 139) x (1 + NF)`,
build 139 re-measured in the same quiet window, medians of three passes, NF from nf139; never a flat "+0.5%".

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `cargo check --all-targets --all-features` with `-D warnings` | exits 0, no warning | Builder | item 9 BUILDER |
| Public interface | `cargo public-api --features fixtures` against api.txt | `listing-diff.py ryo_scheduler` prints nothing (43 public lines) | Builder | item 9 BUILDER |
| Tests | tests.tsv, 38 rows | the 35 rows whose destination is in this crate pass by name, none ignored; the listing, Tastemaker and ryo_profile rows pass by their own lines | Builder (stub-free), Integrator | item 9 |
| Checklist | REVIEW-CHECKLIST.md A1-N59 | every applicable line PASS (item 8) | Builder, Integrator | item 8 |
| Same findings | 12 workloads of short-check.sh | identical to build 139 (every job runs once) | Integrator, gate | per layer, gate |
| G1 instructions, this crate | Callgrind exclusive Ir of `ryo_scheduler` (gate-nocopy.md:13) | +0.2% or less against build 139 (under 1% of the total it is judged inside the total) on fastapi, dagster, hono, ripgrep, root | Integrator | item 9 |
| G1 instructions, program total | total Ir (gate-nocopy.md:13) | +0.2% or less on the same five | Integrator, gate | item 9 |
| G3 allocator calls | Callgrind malloc calls (gate-nocopy.md:15) | +0.5% or less on the same five | Integrator | item 9 |
| G4 test-only symbols | `nm` over `tm`, `vec`, `vec_ts`, `vec_rust` | 0 `CountingSchedulerFake`, `Crossings`, `CountingStore`, `CountingAllocator` symbols | Integrator | item 9 |
| Bar cells: ten-worker wall and ten-worker heap | gate-window.py, table below | each cell `<= b139 x (1 + NF)` | gate | gate |
| Tastemaker ten-worker cell | the replay image's cell (gate-outcome.md:117-126) | at build 139 within its floor once that floor is measured; floor only | gate | gate |
| Landing-gate line (per-step point) | `scheduler.job` (per job, at most per file) | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff | Integrator | item 9 |
| Expected improvements | gate-outcome.md "the scheduler port" | none of its own: the port must not cost (G1 +0.2%). It carries row 13's borrowed jobs; row 13 (the frozen prepared set) is a later perf iteration, at build 139 in this build (gate-outcome.md:172, :431-435); its targets then: fastapi 0.276 s, Django 0.842 s, pandas 1.090 s, dagster 1.668 s ten-worker wall | - | - |

Bar cells the worker threads answer for (gate-outcome.md:172-221; build 139 = nf139 median; NF = noise floor; heap NF in
brackets):

| Bench | Ten-worker wall b139 / NF | Ten-worker heap high water b139 / NF |
|---|---|---|
| dagster | 4,385.3 ms / 1.15% (:172) | 1,492.5 MiB / 0.19% |
| Django | 1,898.9 ms / 1.90% (:179) | 1,411.6 MiB / 1.18% |
| pandas | 2,141.9 ms / 2.58% (:186) | 1,337.6 MiB / 0.07% |
| fastapi | 807.1 ms / 3.95% (:193) | 704.8 MiB / 0.52% |
| hono | 189.6 ms / 5.32% (:200) | 305.9 MiB / 1.98% |
| vite | 328.7 ms / 10.55% (:207) | 330.8 MiB / 1.24% |
| ripgrep | 117.7 ms / 8.84% (:214) | 285.4 MiB / 1.50% |
| clap | 129.2 ms / 16.36% (:221) | 249.5 MiB / 0.20% |

## Before you start

- Read: api.txt (the interface you must produce, 43 public lines); sheet.md sections 5 (the drafted interface, limits
  (a)-(c) of `run`), 5t (files and Tastemaker), 6 (proof), 7 (perf), 8 (benchmarks), 9 (checks), PROFILING; BUILD.md step 3.
- api.txt wins where a moves.tsv note or the sheet's Files list still names `ChildCpu`, `Spread.child_cpu`, a private
  `thread_cpu`, `cpu-time` or `FakeOutcome`: those left the crate (the measuring trait reads no clock; flags-audit F12).
- Your dependencies are the generated stubs (BUILD.md step 3):
  `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`, then
  `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py $C <out>`. The crate is its own workspace root (empty
  `[workspace]`), Ryo dependencies as absolute paths into `<out>`, build 139's lock beside it, resolved offline.
- Ryo crates imported: `idiomatic-sh-ryo-measure` only (`Instruments`). Outside crates (build 139's versions): `rayon
  =1.12.0`, `thiserror =2.0.20`, `dhat =0.3.3` (optional, behind `fixtures`). Dev: `divan =0.1.21`, `dhat`,
  `idiomatic-sh-ryo-measure` (stubs have no `fixtures` feature, so leave it off against the stubs; bead .26 adds
  `features = ["fixtures"]`), the crate itself with `fixtures`.

1. CREATE THE CRATE
   Cargo.toml (moves.tsv row 3):
   - `[package] name = "idiomatic-sh-ryo-scheduler"`, `[lib] name = "ryo_scheduler"`.
   - `[dependencies]` idiomatic-sh-ryo-measure, rayon, thiserror, dhat (`optional = true`). No cpu-time.
   - `[dev-dependencies]` divan, dhat, idiomatic-sh-ryo-measure with `features = ["fixtures"]` (RecordingInstruments,
     CountingAllocator), idiomatic-sh-ryo-scheduler with `features = ["fixtures"]`.
   - `[features] fixtures = ["dep:dhat"]` (test-only: the fakes).
   - `[[bench]] name = "performance"`, `harness = false`.
   src tree:
   ```
   Cargo.toml
   benches/performance.rs
   benches/performance/scheduler/bench.rs
   tests/points.rs                                         scheduler_enters_every_point
   src/lib.rs
   src/cases.rs
   src/outbound.rs
   src/outbound/scheduler.rs
   src/outbound/scheduler/interface.rs                     SchedulerPort (run, on_owner; no default body)
   src/outbound/scheduler/types.rs                         JobCount, JobNumber, WorkerCount, SchedulerFailure, SchedulerPoint + From<SchedulerPoint> for PointName
   src/outbound/scheduler/errors.rs                        SchedulerError
   src/outbound/scheduler/factory.rs                       rayon, rayon_over, sequential
   src/outbound/scheduler/adapters.rs
   src/outbound/scheduler/adapters/rayon.rs                + rayon/adapter.rs (SchedulerRayonAdapter), rayon/adapter_test.rs
   src/outbound/scheduler/adapters/rayon_over.rs           + rayon_over/adapter.rs (SchedulerRayonOverAdapter), rayon_over/adapter_test.rs
   src/outbound/scheduler/adapters/sequential.rs           + sequential/adapter.rs (SchedulerSequentialAdapter), sequential/adapter_test.rs
   src/outbound/scheduler/fixtures.rs                      pub mod fake; #[cfg(test)] mod contract; #[cfg(test)] mod fake_test;
   src/outbound/scheduler/fixtures/contract.rs             CASES, check (crate-private)
   src/outbound/scheduler/fixtures/fake.rs                 SchedulerFake, FailingSchedulerFake, CountingSchedulerFake
   src/outbound/scheduler/fixtures/fake_test.rs
   src/inbound.rs
   src/inbound/use_cases.rs
   src/inbound/use_cases/spread.rs
   src/inbound/use_cases/spread/interface.rs               SpreadUseCase
   src/inbound/use_cases/spread/types.rs                   Spread<T> { values }
   src/inbound/use_cases/spread/use_case.rs                SpreadUseCaseImpl
   src/inbound/use_cases/spread/use_case_test.rs
   src/inbound/use_cases/workers_to_start.rs
   src/inbound/use_cases/workers_to_start/interface.rs     WorkersToStartUseCase
   src/inbound/use_cases/workers_to_start/types.rs         WorkersAsked
   src/inbound/use_cases/workers_to_start/use_case.rs      WorkersToStartUseCaseImpl
   src/inbound/use_cases/workers_to_start/use_case_test.rs
   ```
   `lib.rs`: `pub mod inbound; pub mod outbound; #[cfg(test)] mod cases;` and the flat `pub use` of SchedulerPort, JobCount,
   JobNumber, WorkerCount, SchedulerFailure, SchedulerError, Spread, WorkersAsked (use cases, their Impls, factories and
   fakes stay at their module paths). `scheduler.rs`: adapters `pub(crate)`, fixtures behind `cfg(any(test, feature = "fixtures"))`.

2. MOVE THE CODE (moves.tsv, 56 rows)
   Counts: 6 path-only, 8 signature, 19 rewritten, 5 restored-main, 3 from-branch, 15 left-behind = 56 (line 59 of the
   file is blank).
   Revisions: main = f4ae3bd802, tip = 2a207464c (build 139), W = d2502dca4 (branch claude/wayback-u1-scheduler-port).
   SCHED = crates/ryo/crates/core/src/outbound/scheduler; RUNS = crates/ryo/crates/values/src/domain/runs.

   | Destination concept | Source -> destination | Kind | What changes |
   |---|---|---|---|
   | crate root | tip core/Cargo.toml:21,23,30,35,37,39-40,46-49,52-53 -> Cargo.toml; - -> src/lib.rs, src/outbound.rs | rewritten (3) | as item 1 |
   | crate root | tip core/src/cases.rs -> src/cases.rs | path-only | the case harness, `#[cfg(test)]` |
   | port modules | main SCHED.rs -> src/outbound/scheduler.rs | path-only | adapters `pub(crate)`, errors, factory, interface, types, fixtures |
   | port | main SCHED/interface.rs -> interface.rs | restored-main | `SchedulerPort` with `run`; `run`'s doc gains: one thread per worker within a run; limits (a) per run, (b) nested work may run another worker's loop, (c) closures dropped by the caller |
   | port | tip SCHED/interface.rs:9-13 -> interface.rs | signature | `on_owner(&self, &mut (dyn FnMut() + Send))` kept (M19) with its doc; the default body (:11-13) goes: every adapter and fake answers it |
   | types | tip SCHED/types.rs -> types.rs | path-only | JobCount, JobNumber, WorkerCount; gains `SchedulerFailure`, `SchedulerPoint` |
   | errors | tip SCHED/errors.rs -> errors.rs | signature | `Unavailable { reason: SchedulerFailure }`; `NoWorkers` unchanged |
   | factory | main SCHED/factory.rs -> factory.rs | restored-main | `rayon(WorkerCount, I)`, `rayon_over(P, I)`, `sequential(I)`, each `-> impl SchedulerPort` |
   | adapters | main SCHED/adapters.rs -> adapters.rs | rewritten | three `pub(super) mod` lines: rayon, rayon_over, sequential |
   | adapters/rayon | main SCHED/adapters/rayon.rs -> same | path-only | `pub(crate) mod adapter; #[cfg(test)] mod adapter_test;` |
   | adapters/rayon | main SCHED/adapters/rayon/adapter.rs:1-34,41-90 -> rayon/adapter.rs | rewritten | main's adapter: the owning pool, `refused` (cfg test), `run` (one `scope.spawn` per worker draining one AtomicU32 queue), `built` answers `SchedulerFailure`; `over` leaves for rayon_over |
   | adapters/rayon | tip SCHED/adapters/rayon/adapter.rs:50-66 -> rayon/adapter.rs | rewritten | the `on_owner` override (M19): thread 0 directly when `current_thread_index() == Some(0)`, `install` on a one-thread pool, `broadcast` to worker 0 otherwise |
   | adapters/rayon | tip SCHED/adapters/rayon/adapter_test.rs -> same | signature | `SchedulerFailure`; runs the contract over `rayon(WorkerCount(2))` |
   | adapters/rayon_over | main SCHED/adapters/rayon.rs -> rayon_over.rs | path-only | module file copied for the new directory |
   | adapters/rayon_over | main SCHED/adapters/rayon/adapter.rs:10-18,35-40,49-77 -> rayon_over/adapter.rs | rewritten | `SchedulerRayonOverAdapter` over the caller's pool (`Pool(Box<dyn AsRef<ThreadPool> + Send + Sync>)`), the same `run` loop; never builds or copies the pool |
   | adapters/rayon_over | tip SCHED/adapters/rayon/adapter.rs:50-66 -> rayon_over/adapter.rs | rewritten | the same `on_owner` override over the caller's pool |
   | adapters/rayon_over | - -> rayon_over/adapter_test.rs | rewritten | new: the contract at 1, 2 and 10 threads; jobs run on the caller's pool |
   | adapters/sequential | main SCHED/adapters/sequential.rs, sequential/adapter.rs, sequential/adapter_test.rs -> same | restored-main (3) | the one-thread adapter (25 lines) and its 2 tests; gains `on_owner` (the job once on the calling thread) |
   | fixtures | main SCHED/fixtures.rs -> same | signature | `pub mod fake; #[cfg(test)] mod contract; #[cfg(test)] mod fake_test;` |
   | fixtures | main SCHED/fixtures/contract.rs -> same | rewritten | `CASES`, `check` private; keeps every_job_runs_once, no_jobs_run_no_job, the peak assert; adds a worker on one thread, closures dropped on the caller's thread, `on_owner` on one thread, the `Arc<dyn>` form |
   | fixtures | W core SCHED/adapters/rayon/adapter_test.rs:38-55,86-108 -> fixtures/contract.rs | from-branch | the three `run_from_inside_on_owner_runs_every_job_once_over_{one,two,ten}_workers` rows under their own names |
   | fixtures | main SCHED/fixtures/fake.rs, fake_test.rs -> same | signature (2) | `fails: bool` becomes two fakes, `SchedulerFake` (runs) and `FailingSchedulerFake` (fails), no `FakeOutcome` (F12); `CountingSchedulerFake.blocks: Mutex<Vec<JobCount>>`; dhat behind `fixtures`; both fakes answer `on_owner` |
   | use-case modules | - -> src/inbound.rs, inbound/use_cases.rs, use_cases/spread.rs, use_cases/workers_to_start.rs | rewritten (4) | `mod` lines only |
   | spread | - -> spread/interface.rs, spread/types.rs | rewritten (2) | `SpreadUseCase::spread<J, T>(&self, Vec<J>, impl Fn(J) -> T + Sync) -> Result<Spread<T>, SchedulerError>`; `Spread<T> { values: Vec<T> }` |
   | spread | W executor check_session/jobs.rs:1-48 -> spread/use_case.rs | from-branch | `SpreadUseCaseImpl { scheduler: Arc<dyn SchedulerPort>, workers: WorkerCount, instruments }`: `jobs::run`'s body as it stands (owner thread id, jobs and slots in Mutexes, `workers.clamp(1, count.max(1))` closures, one `run` per set, answers in job order), the port's refusal answered with `?`, panics above u32::MAX jobs; no CPU timing in the crate |
   | spread | W executor check_session/jobs.rs:49-89 -> spread/use_case_test.rs | from-branch | the two jobs tests over `spread`, plus the active-count row |
   | workers_to_start | - -> workers_to_start/interface.rs | rewritten | `WorkersToStartUseCase::workers_to_start(&self, WorkersAsked) -> WorkerCount` |
   | workers_to_start | tip RUNS/types.rs:21-23 -> workers_to_start/types.rs | path-only | `WorkersAsked(pub usize)` unchanged |
   | workers_to_start | tip RUNS/service.rs:1-12 -> workers_to_start/use_case.rs | signature | `WorkersToStartUseCaseImpl { machine: WorkerCount }`, the old body over `self.machine` |
   | workers_to_start | tip RUNS/service_test.rs -> use_case_test.rs | signature | the 3 rows, read as WorkerCount |
   | bench | tip core/benches/performance/scheduler/bench.rs -> benches/performance/scheduler/bench.rs | rewritten | `use` lines re-pointed; each factory and `new` given `InstrumentsOff::new()`; benches added for `spread`, `workers_to_start`, `on_owner` |
   | bench | tip core/benches/performance.rs -> benches/performance.rs | rewritten | the divan main with the scheduler module only |

   LEFT BEHIND (15 rows):
   | Source | Why |
   |---|---|
   | tip RUNS/types.rs:115-121 | `MachineWorkers`, `StartedWorkers` fold into `WorkerCount` (decision 16.3) |
   | tip SCHED/factory.rs | lacks `sequential`; main's restored |
   | tip SCHED/adapters/sequential.rs, sequential/adapter.rs | emptied on the tip; main's restored |
   | main core/src/application/storing/service.rs:80-114 | main's private `spread`, folded into `SpreadUseCase` (decision 16.2) |
   | tip RUNS/constants.rs | `SYNTAX_REJECTED`: the benchmark harness holds it (DECISIONS.md 23.3) |
   | tip SCHED.rs, adapters.rs, adapters/rayon.rs, fixtures.rs, fixtures/contract.rs, fixtures/fake.rs, fixtures/fake_test.rs (7) | built from main's copy |
   | tip RUNS.rs | values' module file; values dissolves |
   | tip SCHED/interface.rs:7-8,14-26 | the tip's `SchedulerPort`; main's restored (on_owner from :9-13) |
   Also staying out: tip executor check_session/jobs.rs (replaced by `spread`); the run_clock files, `RunCounterInstruments`,
   `thread_cpu()` and `GateKit` (outbound/profile's, or withdrawn).

3. MATCH THE PUBLIC INTERFACE (api.txt, 43 public lines: 13 USE CASES, 14 PORTS, 16 FACTORIES)
   - USE CASES (13): `SpreadUseCase` and `spread`; `Spread<T> { values }`; `WorkersToStartUseCase` and `workers_to_start`;
     `WorkersAsked`; `SchedulerPoint` and its 5 variants (`Spread`, `Run`, `Job`, `OnOwner`, `WorkersToStart`);
     `From<SchedulerPoint> for PointName`.
   - PORTS (14): `SchedulerPort: Send + Sync + Debug` with `run` and `on_owner`; `SchedulerError` (`NoWorkers`,
     `Unavailable { reason }`) with `Display` and `Error`; `JobCount`, `JobNumber`, `WorkerCount`; `SchedulerFailure` with
     `Display`.
   - FACTORIES (16): `SpreadUseCaseImpl` with `new<I>(Arc<dyn SchedulerPort>, WorkerCount, I)` and its `impl SpreadUseCase`;
     `WorkersToStartUseCaseImpl` with `new<I>(WorkerCount, I)` and its impl; `factory::rayon<I>`, `factory::rayon_over<P, I>`,
     `factory::sequential<I>`; behind `fixtures`: `CountingSchedulerFake` (field `blocks`) and its impl, `SchedulerFake` and
     its impl, `FailingSchedulerFake` and its impl.
   - Derives: write each `[derives: ..]` tag of api.txt as `#[derive(..)]` (10 tags); derive impls are not listing lines.
   - NOT public: `impl SchedulerPort for Arc<P>`; the free `spread` and `workers_to_start`; the contract (`CASES`, `check`,
     cfg test); the adapters; `FakeOutcome`; `ChildCpu`; every line under NO LONGER PUBLIC.

4. DEPENDENCY INJECTION AND NO FLAGS
   a) Constructors:
   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `factory::rayon<I: Instruments>(WorkerCount, I)` | the worker count (once), the measuring adapter | edges/sdk, edges/cli |
   | `factory::rayon_over<P: AsRef<ThreadPool> + Send + Sync + 'static, I: Instruments>(P, I)` | a pool the caller owns, the measuring adapter | edges/sdk (the benchmark harness's pool, Tastemaker's composition) |
   | `factory::sequential<I: Instruments>(I)` | the measuring adapter | tests, the core bench |
   | `SpreadUseCaseImpl::new<I: Instruments>(Arc<dyn SchedulerPort>, WorkerCount, I)` | the scheduler, the started worker count, the measuring adapter | edges/sdk, edges/cli (handed to lint) |
   | `WorkersToStartUseCaseImpl::new<I: Instruments>(WorkerCount, I)` | the machine's worker count (the edge reads the machine), the measuring adapter | edges/sdk, edges/cli |
   `I` is generic, never `dyn`. The port is held as `Arc<dyn SchedulerPort>`, crossed once per set; jobs are boxed
   closures, one indirect call per job (decision 16.4, measured within noise).
   b) Never built or reached for inside the crate: the machine's core count (no I/O: the edge reads it); a clock or CPU
      timer (`worker_cpu` is the profiling adapter's reading at `scheduler.job`); a measuring adapter or `ryo_profile`; a
      store or another crate's service; a global or static; a thread-local session (lint's); a pool other than the one the
      factory builds or is handed.
   c) No config flags. The only feature is the test-only `fixtures` (`dep:dhat`, listed in `test-only-features`). No
      environment read (`RAYON_NUM_THREADS` is the bench runner's input to its own pool; the engine's pool is sized by
      `WorkerCount` through the factory), no mode or boolean argument, no `cfg` switch beyond `test` and `fixtures`.
   | Build 139 mechanism | What replaces it |
   |---|---|
   | F12: `SchedulerFake.fails: bool` (main), proposed `outcome: FakeOutcome` | two fakes: `SchedulerFake` and `FailingSchedulerFake` |
   | `on_owner`'s default body (one `run` of one job) | no default: every adapter and fake answers it |
   | `jobs::run` reaching rayon directly in the executor | `SpreadUseCase` over the port |
   | `jobs::run`'s private CPU timer (`cpu_time::ThreadTime`) | none in the crate; `RunCounterInstruments` at `scheduler.job` (measuring images only) |
   | `MachineWorkers`, `StartedWorkers`, `WorkersAsked` passed per call | `WorkerCount` given once at `new` |
   Swappable part taken instead: the pool and its adapter (rayon, rayon over a given pool, sequential), picked by the edge.
   d) Measuring: the block below. Default compositions pass `InstrumentsOff`.
   4. PROFILE (item 4 d)
      TAKES INSTRUMENTS: `SpreadUseCaseImpl::new`, `WorkersToStartUseCaseImpl::new`, `factory::rayon`, `factory::rayon_over`,
         `factory::sequential`, each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn); the edge
         hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate images)
      POINTS: `scheduler.spread` (`Spread`); `scheduler.run` (`Run`); `scheduler.job` (`Job`) (per step); `scheduler.on_owner`
         (`OnOwner`); `scheduler.workers_to_start` (`WorkersToStart`)
      OUTCOMES: `instruments.outcome(point, OutcomeName)`, each a constant in types.rs: at `scheduler.run`,
         `scheduler.on_owner` and `scheduler.spread`: `ran`, `no_workers`, `unavailable`
      NOT MEASURED AT A POINT: per element, measured out of process by crate:
         spread: one answer put in its slot in job order: none: per-element
         run: the atomic fetch of the next job number: none: per-element
      SWAPPABLE PARTS: the pool and its adapter (rayon, rayon over a given pool, sequential): the edge picks a factory
         (`rayon_over` takes the pool itself) and hands `Arc<dyn SchedulerPort>` to the use case and lint
      OWNS: P11 thread utilisation: `worker_cpu` is `RunCounterInstruments`' reading at `scheduler.job` (measuring images
         only; 0 with `InstrumentsOff`); per-thread CPU at exit and `P11-utilisation` from the collector run
      BENCH: benches/performance.rs (divan, harness = false) through the public `new` and factories with
         `InstrumentsOff::new()` and the fixtures: `run` (64 jobs on each adapter); `spread` (64 jobs over each adapter);
         `workers_to_start`; `on_owner` (rayon and sequential), each at N and 4N printing ns-per-element,
         ns-per-element-4n, growth-percent
      LANDING GATE:
         `scheduler.job` (per job, at most per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff.
      MAY IMPORT: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingInstruments, CountingAllocator)
      DONE WHEN: (INTEGRATOR, bead .26, once benchmarks (.25) has joined; repeated in item 9)
      cargo bench -p idiomatic-sh-ryo-scheduler --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
      benchmark-collector profile crate:ryo_scheduler --by-crate --observers all --out /tmp/ryo_scheduler-profile   exits 0 and writes /tmp/ryo_scheduler-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/scheduler && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_scheduler-profile --crate ryo_scheduler   prints nothing

5. WRITE THE TESTS (tests.tsv, 38 rows: 14 carried, 8 restated, 16 new)
   In this crate: 35 rows (the bench among them). Elsewhere: the listing check, the Tastemaker rule, and
   `spread_counts_only_the_cpu_of_jobs_off_the_calling_thread` (moved to ryo_profile's run_counters/service_test.rs).
   Every adapter test and every fake runs `contract::check`. Rows that say `FakeOutcome::Fails` use `FailingSchedulerFake`.
   | Group | Tests (file) |
   |---|---|
   | Contract (fixtures/contract.rs) | carried `every_job_runs_once`, `no_jobs_run_no_job`; restated `run_from_inside_on_owner_runs_every_job_once_over_one_worker`, `.._over_two_workers`, `.._over_ten_workers`; new `a_worker_stays_on_one_thread_for_the_whole_run`, `a_shared_scheduler_runs_every_job_once` (`Arc<dyn>` by deref), `the_closures_are_dropped_on_the_callers_thread`, `on_owner_lands_on_one_thread_every_call`, `run_enters_one_job_point_per_job_on_its_thread` (`RecordingInstruments`) |
   | rayon adapter (rayon/adapter_test.rs) | carried `succeeds`, `refuses`; restated `succeeds` (1 row), `refuses` (2 rows); new `refuses` (`on_owner_cannot_run_over_a_pool_that_could_not_be_built`) |
   | rayon_over adapter | new `succeeds` (1, 2, 10 threads; jobs on the caller's pool), `refuses` (NoWorkers) |
   | sequential adapter | carried `succeeds`, `refuses` |
   | Fakes (fixtures/fake_test.rs) | carried `succeeds`, `refuses`, `fails` (`FailingSchedulerFake`), `succeeds` (2 rows), `refuses` (1 row), `fails` (1 row); new `fails` (`on_owner_fails_when_the_fake_was_told_to_fail`); carried `CountingSchedulerFake` (fixture, no test function) |
   | spread (spread/use_case_test.rs) | restated `a_set_of_jobs_is_one_port_call_and_answers_in_admission_order`, `an_empty_set_is_one_call_with_no_jobs`; new `spread_hands_run_the_active_worker_count`, `spread_answers_the_ports_refusal` (`FailingSchedulerFake`), `spread_allocates_once_per_set` (dhat, 10 and 1,000 jobs) |
   | workers_to_start | carried `succeeds` (3 rows) |
   | Points (N42) | new `scheduler_enters_every_point` (tests/points.rs, `RecordingInstruments::new()`) |
   | Bench | restated `scheduler workload (divan: run over rayon, rayon_over, sequential with 64 jobs; spread; workers_to_start; on_owner)`; no `thread_cpu` bench (the clock left the crate) |
   | Elsewhere | new `listing: the port takes no settings` (checks, every gate); new `tastemaker: one-place-spreads-jobs`; new `spread_counts_only_the_cpu_of_jobs_off_the_calling_thread` (ryo_profile) |

6. HOLD THE PERFORMANCE
   | Perf gain it carries | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | row 54: per-worker memory budget, divisor = the set's active count min(workers, jobs), made and dropped inside each job | `SpreadUseCaseImpl::spread` hands `run` `workers.clamp(1, count.max(1))` closures | `WorkerCount` given once (`rayon(WorkerCount)`, `SpreadUseCaseImpl::new`); the port takes no settings |
   | row 13: many workers sharing a frozen prepared set (later iteration) | `run`'s closures borrow (`+ '_`): jobs need not be owned or `'static` | `run(&self, &mut [Box<dyn FnMut(JobNumber) + Send + '_>], JobCount)` |
   Mechanisms not to change (mechanisms.md): M19 (`on_owner` on the pool's owner thread, kept as build 139 has it), M33
   (`spread`, `workers_to_start`, boxed closures: build 139's `jobs::run`, one definition), M37 (cross-file work spread
   only for a large cohort: project's rule, unchanged).
   How each Success perf criterion is measured (all Integrator):
   | Criterion | Command (item 9) | Workload |
   |---|---|---|
   | G1 | `PRICE_BY_CRATE=1 MECH_PROJECT=<p> ... price-root-split.py scheduler-gate` (traces from price-line-run.py with `PRICE_COMPARE_TAG=scheduler-gate`) | fastapi dagster hono ripgrep root |
   | G3 | `price-malloc-calls.py scheduler-gate <p>` | fastapi dagster hono ripgrep root |
   | G4 | `nm --defined-only` over the four images | tm vec vec_ts vec_rust |
   | ten-worker wall and heap | the gate's gate-window.py and gate-compare.py (gate-outcome.md:71-78) | the eight benches |
   | growth | `cargo bench ... --sample-count 3` | the crate's bench at N and 4N |

6b. THE BENCHMARKS THAT PROVE IT
   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | `benches/performance.rs` (divan) | `run`, `spread`, `workers_to_start`, `on_owner` over each adapter, linear growth; Asymptote `performance/scheduler` lock | `cargo bench -p idiomatic-sh-ryo-scheduler --bench performance --no-run`; then `-- --sample-count 3` | builds (it did not build on the tip); prints the three growth measures per bench | Builder compiles (`cargo check --all-targets`), Integrator runs |
   | Ruff, Oxlint, Clippy linter benches, ten workers (gate window) | the port route holds the ten-worker wall and heap; the harness's pool reaches `rayon_over` | `bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate<rev> b139=$R new=<images>@<rev>"`, then `python3 -IB $E/build/tm-int/scripts/gate-compare.py gate<rev>` (gate-outcome.md:71-78) | exit 0: no cell FAILs | gate |
   | linter parity (Ruff 12,770, Oxlint 2,644, Clippy 1,015 cases) | every job runs once: scores unchanged | `python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py` | scores equal build 139's | gate |
   | 12-workload findings | every job runs once, findings unchanged | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh <rev> --images $OUTDIR` | exits 0, every step PASS | Integrator per layer, gate |
   | price-line instructions by crate | G1 for `ryo_scheduler` and the total | price-root-split.py lines of item 9 | within +0.2% | Integrator |
   | price-malloc-calls | G3 | price-malloc-calls.py lines of item 9 | within +0.5% | Integrator |
   | allocation test | O(1) allocations per set, none per job | `cargo test -p idiomatic-sh-ryo-scheduler --features fixtures spread_allocates_once_per_set` | passes | Integrator |
   | Tastemaker replay image (`tm --tm-batch`), ten workers | the Tastemaker workload's ten-worker cell through the new SDK | the gate window | at build 139 within its floor (floor measured first) | gate |
   | the benchmark crate's own scheduler port (`benchmark::outbound::scheduler::factory::threads()`) | not this crate (decision 16.5) | - | - | - |

7. TASTEMAKER ENTRIES
   - `crate-scheduler`: package idiomatic-sh-ryo-scheduler, library ryo_scheduler, at crates/outbound/idiomatic-sh-ryo-scheduler.
   - `nu-hex-scheduler`: nu-hex 0.4.0 layers inside the crate.
   - `internal-package-allowlist` for the crate's Cargo.toml: `allowed-packages = ["idiomatic-sh-ryo-measure"]`.
   - `port-takes-no-settings` with its scenario `scheduler-tells-its-worker-count` (glob `**/src/outbound/*/interface.rs`,
     unchanged at the new path).
   - `one-place-spreads-jobs` (client-at-adapter: only an adapter names rayon) and `test-only-features` for
     `idiomatic-sh-ryo-scheduler/fixtures` (drafted in sheet 5t).
   - Shared rules that reach it: `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`,
     `factory-calls`, `no-sync-in-public-api`, `no-default-trait-methods`, `use-case-methods`.

8. CHECKLIST: verify every line before you say done
   "outputs" = `python3 $C/checks/profiling.py outputs /tmp/ryo_scheduler-profile --crate ryo_scheduler` prints nothing for the
   line's measure (Integrator). Lines marked n/a: profiling.md section 3 gives `n` for scheduler.
   | # | Check | How you verify it for this crate | Who |
   |---|---|---|---|
   | A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | api.txt sections; `listing-diff.py` | Builder |
   | A2 | use cases are traits named like their directory; nothing else public but reachable types | `SpreadUseCase` (spread/), `WorkersToStartUseCase` (workers_to_start/); `Spread<T>`, `WorkersAsked`, `SchedulerPoint` | Builder |
   | A3 | each port declared by the crate that uses it, or a shared crate | `SchedulerPort` used by lint, project and the SDK: declared here | Builder |
   | A4 | everything an implementer needs is public | adapters and fakes build against the public port | Builder |
   | A5 | everything else private, reasons listed | adapters `pub(crate)`; contract cfg test | Builder |
   | A6 | one factory per adapter, only edges call them | `rayon`, `rayon_over`, `sequential`; Tastemaker `factory-calls` | Integrator |
   | A7 | public API equals api.txt line for line | `cargo public-api --features fixtures -sss` + `listing-diff.py ryo_scheduler` prints nothing | Builder |
   | B1 | no public `Option` | `python3 $C/checks/check-plain.py` prints nothing for scheduler | Builder |
   | B2 | no bare primitives in public signatures | check-plain.py | Builder |
   | B3 | one definition per concept | `python3 $C/checks/check-types.py`; one `WorkerCount` | Builder |
   | B4 | every enum lists variants, every struct fields | compiles against api.txt | Builder |
   | B5 | no layout word in a signature | none on the listing | Builder |
   | C1 | long-lived dependencies through `new` | scheduler, worker counts, pool, adapter at `new` and factories | Builder |
   | C2 | no store type in a method | `python3 $C/checks/check-di.py` prints nothing | Builder |
   | C3 | methods take only what they act on | `spread(jobs, work)`, `workers_to_start(asked)`, `run(workers, count)` | Builder |
   | C4 | injected types generic; env trait past three deps | `SpreadUseCaseImpl<I>` holds `Arc<dyn SchedulerPort>`, a count and `I` | Builder |
   | C5 | `dyn` only once per call or file | `Arc<dyn SchedulerPort>` per set; boxed jobs per job (decision 16.4) | Builder |
   | C6 | only edges name concrete implementations | adapters `pub(crate)` | Integrator (`tm check`) |
   | C7 | a fixture implements each port in a few lines; a fake drives a test | `SchedulerFake`, `FailingSchedulerFake`, `CountingSchedulerFake` | Builder |
   | D1 | spec matches namespace | `nu-hex` for outbound (`nu-hex-scheduler`) | Integrator (`tm check`) |
   | D2 | every file a concept dir plus primitive name | `python3 $C/checks/check-files.py $C` prints nothing; the tree of item 1 | Builder |
   | D3 | behaviour one trait in interface.rs, impl in the role file, no I/O in domain | use cases in `inbound/use_cases/*/{interface,use_case}.rs`; no domain concept | Builder |
   | D4 | no file over the length rule, no catch-all names | names of item 1 | Integrator (`tm check`) |
   | D5 | imports only what directions allow | `python3 $C/checks/check-graph.py`; IMPORTS `measure` = MAY IMPORT | Builder |
   | E1 | no open tm-violations row | V65 FIXED | Builder |
   | E2 | `crate-scheduler` and spec entry exist at the new path | item 7 entries; `tm check crates/ryo` | Integrator |
   | E3 | rules hard-coding old paths have new versions | `port-takes-no-settings` glob holds at the new path | Builder |
   | E4 | new rules relied on are drafted | `one-place-spreads-jobs`, `test-only-features`, section 10 rules in tm-entries.md | Builder |
   | F1 | every live gain names a listing item | item 6 table (rows 54, 13) | Builder |
   | F2 | hot data stays in the store | no cells | Builder |
   | F3 | allocation tests where hot data is touched | `spread_allocates_once_per_set` | Integrator |
   | F4 | PERF names cells, bar rule, G1, improvements | Success tables ("none of its own", row 13's cells named) | Builder |
   | G1 | benchmarks reaching the crate still build | `cargo bench -p idiomatic-sh-ryo-scheduler --bench performance --no-run`; benchmarks/sheet.md part 5 (e) | Integrator |
   | G2 | stderr keys and events the gate reads still produced | `worker_cpu` from `RunCounterInstruments` at `scheduler.job` in the measuring images | Integrator |
   | H1 | "Owns" is one thing | numbered jobs on worker threads | Builder |
   | H2 | each lever changeable inside this crate | rows 54 and 13 land in `spread` alone | Builder |
   | I1 | no open choice; DONE WHEN lines are commands | `python3 $C/checks/check-workorders.py $C` prints nothing for scheduler | Builder |
   | I2 | moves.tsv covers every file | `python3 $C/checks/coverage.py` 0 failures | Builder |
   | I3 | tests.tsv carries every old test or says why | item 5 | Builder |
   | I4 | DONE WHEN commands run as written, results stated | item 9 | Builder |
   | I5 | contracts compile together | stub workspace `cargo check` 0 errors 0 warnings | Builder |
   | J1 | quoted signatures match the code | `python3 $C/checks/check-quotes.py` | Builder |
   | J2 | no trait without a fate | `python3 $C/checks/check-ledger.py` | Builder |
   | J3 | summary matches listing | summary.md against api.txt | Builder |
   | K1 | dataflow.dot nodes match listing | use cases, port, factories and their edges in dataflow.dot | Builder |
   | K2 | dataflow.py passes | `python3 $C/checks/dataflow.py` 0 failures | Builder |
   | K3 | composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace with `-D warnings` | Builder |
   | L1 | no language concept | `python3 $C/checks/leaks.py` 0 leaks | Builder |
   | L2 | no linter or benchmark rule concept | leaks.py | Builder |
   | L3 | engine names no hard-coded relation or word | none named | Builder |
   | L4 | no Ryo crate reads benchmark packs | leaks.py, check-graph.py | Builder |
   | M1 | a semantic family can be added without changing the contract | generic jobs | Builder |
   | M2 | no relation assumed filled by the parser | none named | Builder |
   | M3 | repository-wide answers reach rules | a set of jobs can be any shape | Builder |
   | M4 | a whole-program phase could be added first | it is one more job set | Builder |
   | M5 | nothing semantic folded or dropped | none held | Builder |
   | N1 | wall time P1 | outputs `P1-wall`; ten-worker wall cells | Integrator |
   | N2 | CPU time P2 | outputs `P2-cpu` | Integrator |
   | N3 | phase clocks P3 | n/a: produces no phase clock | - |
   | N4 | start-up P4 | n/a: start-up is sdk, cli, images | - |
   | N5 | warm and one edit P5 | n/a: owns none | - |
   | N6 | CPU samples P6 | outputs `P6-samples` | Integrator |
   | N7 | off-CPU P7 | outputs: `off_cpu_ns` per point | Integrator |
   | N8 | call time P8 | outputs: clock row per point | Integrator |
   | N9 | latency P9 | outputs: p50/p90/p99/max per point | Integrator |
   | N10 | thread utilisation P11 | outputs: per-thread CPU at exit and `P11-utilisation` (OWNS line) | Integrator |
   | N11 | start-up by crate P12 | outputs `P12-startup-ir` of the zero-file run profile | Integrator |
   | N12 | instructions P13, G1, `PRICE_BY_CRATE=1` command | price-root-split.py lines of item 9 | Integrator |
   | N13 | inclusive instructions P14 | outputs `P14-inclusive` | Integrator |
   | N14 | cache misses P15 | outputs `P15-cache-misses` | Integrator |
   | N15 | branch misses P16 | outputs `P16-branch-misses` | Integrator |
   | N16 | hardware counters P17 | outputs (`unsupported` on this host) | Integrator |
   | N17 | peak RSS P18 | outputs `P18-peak-rss` | Integrator |
   | N18 | peak heap P19 | outputs `P19-peak-heap`; ten-worker heap cells | Integrator |
   | N19 | heap at peak P20 | outputs `P20-heap-at-peak` | Integrator |
   | N20 | allocator calls P21, G3 | outputs `P21-alloc-calls`; price-malloc-calls.py lines | Integrator |
   | N21 | allocated bytes P22 | outputs `P22-alloc-bytes` | Integrator |
   | N22 | allocations independent of N | `spread_allocates_once_per_set` (10 and 1,000 jobs) | Integrator |
   | N23 | cell crossings P24 | n/a: touches no cell | - |
   | N24 | retained bytes P25 | n/a: execute's and the store's | - |
   | N25 | page faults P26 | outputs | Integrator |
   | N26 | context switches P27 | outputs | Integrator |
   | N27 | CPU migrations P28 | outputs | Integrator |
   | N28 | syscalls by crate P29 | outputs `P29-syscalls` | Integrator |
   | N29 | file bytes P30 | outputs `P30-io-bytes` | Integrator |
   | N30 | kept-store size P31 | n/a: the cache's | - |
   | N31 | session counters P32 | `worker_cpu` still printed under build 139's name by `RunCounterInstruments` in the measuring images | Integrator |
   | N32 | node counters P33 | n/a: counts no node runs | - |
   | N33 | rows in and out P34 | outputs: counts rows carry `rows_in`, `rows_out` | Integrator |
   | N34 | outcomes P35 | OUTCOMES line of item 4 d; outputs counts rows | Integrator |
   | N35 | growth P36 | bench prints the three growth measures at N and 4N | Integrator |
   | N36 | micro-bench P37 covers every use case and port method | `run`, `spread`, `workers_to_start`, `on_owner` | Builder (compiles), Integrator |
   | N37 | per-rule compile times P38 | n/a: compiles no rules | - |
   | N38 | binary size by crate P39 | outputs `P39-binary-bytes` | Integrator |
   | N39 | compile time by crate P40 | outputs `P40-compile-s` | Integrator |
   | N40 | tool: clock | outputs: clock row per point; none with `InstrumentsOff` | Integrator |
   | N41 | tool: allocations | outputs: allocations row per point | Integrator |
   | N42 | tool: counts; `scheduler_enters_every_point` | tests/points.rs passes | Integrator |
   | N43 | tool: trace | outputs: a span per point | Integrator |
   | N44 | tool: instructions | outputs | Integrator |
   | N45 | tool: samples | outputs: point markers | Integrator |
   | N46 | tool: heap | outputs: heap row per point | Integrator |
   | N47 | tool: hardware | outputs (or `unsupported`) | Integrator |
   | N48 | run counters read through the adapter only | build 139's `child_cpu`/`worker_cpu` read by `RunCounterInstruments` at `scheduler.job`; 0 with `InstrumentsOff` | Integrator (`gate-compare.py` phase keys, measuring images) |
   | N49 | every crossed constructor takes `I: Instruments` | both `Impl::new` and the three factories | Builder |
   | N50 | `SchedulerPoint` enum and `From<SchedulerPoint> for PointName` | api.txt USE CASES; POINTS line | Builder |
   | N51 | no point in a per-element loop | NOT MEASURED AT A POINT lines | Builder |
   | N52 | every part worth swapping is injected | SWAPPABLE PARTS line | Builder |
   | N53 | no engine crate names a real tool or times itself | Cargo.toml has no ryo_profile, no cpu-time; `cargo tree` prints 2 (item 9) | Integrator |
   | N54 | zero cost off: product and gate pass `InstrumentsOff` | G1 lines of item 9; edges compose | Integrator |
   | N55 | per-step points have landing-gate lines | LANDING GATE line for `scheduler.job` | Builder |
   | N56 | PROFILE item complete | `python3 $C/checks/profiling.py static outbound/scheduler` prints nothing | Builder |
   | N57 | IMPORTS names measure | sheet IMPORTS `measure` = MAY IMPORT | Builder |
   | N58 | no withdrawn profiling design | profiling.py static | Builder |
   | N59 | crate in every per-crate measure's output | outputs prints no `MISSING` line | Integrator |

9. DONE WHEN:
   BUILDER (in your worktree, against the stubs; these and only these finish the bead):
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-scheduler --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-scheduler --features fixtures -sss > /tmp/ryo_scheduler.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_scheduler /tmp/ryo_scheduler.api   prints nothing (rustdoc JSON of the crate may stand in for the text)
      cargo test -p idiomatic-sh-ryo-scheduler --features fixtures --no-fail-fast   every test that reaches no stub body passes, none ignored; each that panics at a stub's `todo!()` is listed by name as STUB-GAP in build-notes.md
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/scheduler   prints nothing
   INTEGRATOR (bead .26 runs these when the crate joins; not yours):
      cargo test -p idiomatic-sh-ryo-scheduler --features fixtures   exits 0: the tests.tsv rows whose destination is in this crate pass by name, none ignored
      cargo bench -p idiomatic-sh-ryo-scheduler --bench performance --no-run   exits 0
      cargo tree -p idiomatic-sh-ryo-scheduler --edges normal --depth 1 | grep -c 'idiomatic-sh-ryo'   prints 2 (itself and idiomatic-sh-ryo-measure)
      git grep -l -E '^rayon' -- 'crates/ryo/crates/*/*/Cargo.toml' | grep -v -E 'idiomatic-sh-ryo-scheduler/|crates/languages/'   prints nothing
         (one place spreads jobs; corpus drops main's par_iter with its listed stat; the Rust language's JobSchedulingPort
         runs on the caller's pool, decision 16.5)
      git grep -n 'check_session::jobs' -- crates/ryo   prints nothing
      tm check crates/ryo   passes crate-scheduler, nu-hex-scheduler and the allowlist with no new violation
      PRICE_BY_CRATE=1 MECH_PROJECT=fastapi python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py scheduler-gate   prints ryo_scheduler and the total within +0.2% of build 139 (G1; traces from price-line-run.py with PRICE_COMPARE_TAG=scheduler-gate)
      for p in dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py scheduler-gate; done   prints ryo_scheduler and the total within +0.2% of build 139 on each (G1)
      for p in fastapi dagster hono ripgrep root; do python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py scheduler-gate $p; done   prints allocator calls within +0.5% of build 139 on each (G3)
      nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust | grep -cE 'CountingSchedulerFake|Crossings|CountingStore|CountingAllocator'   prints 0 (G4)
      cargo bench -p idiomatic-sh-ryo-scheduler --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
      benchmark-collector profile crate:ryo_scheduler --by-crate --observers all --out /tmp/ryo_scheduler-profile   exits 0 and writes /tmp/ryo_scheduler-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_scheduler-profile --crate ryo_scheduler   prints nothing

10. DO NOT
   - Add a public item or the blanket `impl SchedulerPort for Arc<P>`.
   - Add an owner-thread method beside `on_owner`, or give `on_owner` a default body.
   - Change `run`'s signature or make it generic (decision 16.4).
   - Make `spread` or `workers_to_start` a free function again.
   - Take the scheduler or a worker count in a use-case method.
   - Drop the sequential adapter or a fake.
   - Add a `FakeOutcome` or a `fails` flag (F12).
   - Import a Ryo crate other than measure.
   - Read the machine (no I/O) in the crate.
   - Time, count or trace anything outside the injected adapter (no CPU timer, no cpu-time); import `ryo_profile`; build an adapter or a tool inside the crate.
   - Put a point inside a per-cell, per-row, per-element or per-token loop.
   - Touch any file outside this crate's folder, the files moves.tsv names, and build-notes.md (BUILD.md step 3).
   - Edit a contracts page: write a wrong instruction's fix in build-notes.md and carry on.

Decisions this page carries (DECISIONS.md, accepted 29 Nov): 16.1 (MOVE) `on_owner` stays, M19; 16.2 `spread` lives here,
public, as a use case; 16.3 `workers_to_start` moves here, `MachineWorkers` and `StartedWorkers` fold into `WorkerCount`;
16.4 jobs stay boxed closures; 16.5 the benchmark's and the Rust language's scheduling contracts stay where they are; 16.6
same-layer imports allowed when acyclic (the store's import of `WorkerCount` is overtaken by store 13.5: the store
imports table and measure only); 16.7 the SDK holds `Arc<dyn SchedulerPort>` and calls by deref, no blanket impl.
