# Build outbound/scheduler

BEAD: ryo-fmx3.1.13.23.5.19            WORKTREE: /workspaces/ryo-build/scheduler
BRANCH: claude/ryo-tree-scheduler            PR BASE: claude/ryo-tree-cache
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-scheduler  (library ryo_scheduler)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. OUTDIR = the image directory of
/workspaces/ryo-poc-evidence/next/build/one-engine/scripts/build.sh for the branch head under test.

The scheduler runs a set of numbered jobs on a fixed number of worker threads. It declares the port `SchedulerPort`
(`run`, and `on_owner`, which runs a job on the pool's owner thread so lint reaches its thread-local session), offers
the use cases `SpreadUseCase` and `WorkersToStartUseCase`, and builds three adapters (rayon, rayon over a given pool,
sequential). The crate reads no clock: build 139's `worker_cpu` is the profiling adapter's reading at
`scheduler.off_owner_job`.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.19 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.20 | the spec this build follows (spec.md section 0) | open |
| ryo-fmx3.1.13.23.4.17 | the crate's contract sheet (sheet.md) | open |

## 1. Inputs

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface (55 public lines: 16 USE CASES, 20 PORTS, 19 FACTORIES) your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes (57 rows) |
| tests.tsv | every test that must pass (39 rows: 14 carried, 8 restated, 17 new) |
| sheet.md | the evidence: sections 5 (the interface and the three limits of `run`), 5t (files and Tastemaker), 6 (proof), 7 (perf), 8 (benchmarks), 9 (checks), Profiling |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py $C <out>`
3. The crate is its own workspace root (empty `[workspace]`), Ryo dependencies as absolute paths into `<out>`, build
   139's lock beside it, resolved offline.

## 2. Success criteria

Bar rule for every gate cell (gate-outcome.md "The rule"): `median(new) <= median(build 139) x (1 + NF)`, build 139
re-measured in the same quiet window, medians of three passes, NF from the build 139 noise-floor run; never a flat
"+0.5%".

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles (`cargo check --all-targets --all-features` with `-D warnings`) | 0 errors, 0 warnings | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-scheduler --all-targets --all-features --offline` | Builder |
| S2 | interface (`cargo public-api -sss` with `--features fixtures`) | `listing-diff.py ryo_scheduler` prints nothing (55 public lines) | `cargo public-api ... --features fixtures -sss` then `listing-diff.py` (section 5) | Builder |
| S3 | tests | the case rows pass in their enclosing succeeds/refuses/fails or contract tests, none ignored; fake_test exercises the counting fixture, I2/I10 build/run divan, B2 and I4/I6 verify the external rows | `cargo test -p idiomatic-sh-ryo-scheduler --features fixtures` | Builder (stub-free), Integrator |
| S4 | checklist | every applicable line A1 to N59 PASS | section 4 | Builder, Integrator |
| S5 | same findings | 12 workloads of short-check.sh identical to build 139 | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh <rev> --images $OUTDIR` | Integrator, gate |
| S6 | G1 instructions, this crate | Callgrind exclusive Ir of `ryo_scheduler` +0.2% or less (under 1% of the total it is judged inside the total) on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13) | `price-root-split.py` lines of section 5 | Integrator |
| S7 | G1 instructions, program total | +0.2% or less on the same five | same | Integrator, gate |
| S8 | G3 allocator calls | +0.5% or less on the same five (gate-nocopy.md:15) | `price-malloc-calls.py` lines of section 5 | Integrator |
| S9 | G4 test-only symbols | 0 `CountingSchedulerFake`, `Crossings`, `CountingStore`, `dhat` symbols in `tm`, `vec`, `vec_ts`, `vec_rust` | `nm` line of section 5 | Integrator |
| S10 | bar cells: ten-worker wall and heap | each cell `<= b139 x (1 + NF)` (table below) | gate-window.py | gate |
| S11 | Tastemaker ten-worker cell | the replay image's cell (gate-outcome.md section 8.3) at build 139 within its floor once that floor is measured | the gate window | gate |
| S12 | landing-gate line `scheduler.job` (per job, per file-shard, project-shard, admission or delivery chunk) | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff | `price-root-split.py` | Integrator |
| S13 | expected improvements | none of its own: the port must not cost (G1 +0.2%). It carries row 13's borrowed jobs; row 13 (the frozen prepared set) is built in programs, symbols and screen from the first build (owner D7; BUILD.md; gate-outcome.md sections 8.4, 8.7); its targets: fastapi 0.276 s, Django 0.842 s, pandas 1.090 s, dagster 1.668 s ten-worker wall | - | - |

Bar cells the worker threads answer for (gate-outcome.md section 8.4; build 139 = the noise-floor run's median):

| Bench | Ten-worker wall b139 / NF | Ten-worker heap high water b139 / NF |
|---|---|---|
| dagster | 4,385.3 ms / 1.15% | 1,492.5 MiB / 0.19% |
| Django | 1,898.9 ms / 1.90% | 1,411.6 MiB / 1.18% |
| pandas | 2,141.9 ms / 2.58% | 1,337.6 MiB / 0.07% |
| fastapi | 807.1 ms / 3.95% | 704.8 MiB / 0.52% |
| hono | 189.6 ms / 5.32% | 305.9 MiB / 1.98% |
| vite | 328.7 ms / 10.55% | 330.8 MiB / 1.24% |
| ripgrep | 117.7 ms / 8.84% | 285.4 MiB / 1.50% |
| clap | 129.2 ms / 16.36% | 249.5 MiB / 0.20% |

## 3. Steps

1. CREATE THE CRATE
   `Cargo.toml` (moves.tsv row 3):

   | Section | Content |
   |---|---|
   | `[package]`, `[lib]` | `[package] name = "idiomatic-sh-ryo-scheduler"`, `[lib] name = "ryo_scheduler"` |
   | `[dependencies]` | idiomatic-sh-ryo-measure; `rayon =1.12.0`; `thiserror =2.0.20`; `dhat =0.3.3` (`optional = true`). No cpu-time. |
   | `[dev-dependencies]` | `divan =0.1.21`, dhat, idiomatic-sh-ryo-measure with `features = ["fixtures"]` (`RecordingInstruments`, `reports_every_point`; the stubs carry the feature), idiomatic-sh-ryo-scheduler with `features = ["fixtures"]` |
   | `[features]` | `fixtures = ["dep:dhat"]` (test-only: the fakes) |
   | `[[bench]]` | `[[bench]] name = "performance"`, `harness = false` |

   The `src` tree:

   ```text
   idiomatic-sh-ryo-scheduler/
   ├── Cargo.toml   # the manifest
   ├── benches/   # benchmarks only; never built into the product
   │   ├── performance.rs   # the bench main (divan)
   │   └── performance/   # the bench workloads
   │       └── scheduler/   # the `scheduler` concept
   │           └── bench.rs   # the bench workload
   ├── tests/   # integration tests, each its own binary
   │   ├── spread_allocations.rs   # single-test dhat binary
   │   └── points.rs   # scheduler_enters_every_point
   └── src/   # the crate's code, laid out by concept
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
       │       ├── fixtures.rs   # pub mod fake; #[cfg(test)] pub(crate) mod contract;
       │       └── fixtures/   # test fakes and the contract cases
       │           ├── contract.rs   # private CASES, crate-visible check
       │           ├── fake.rs   # SchedulerFake, FailingSchedulerFake, CountingSchedulerFake, HeapBlocks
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
               │   └── use_case_test.rs   # the use case's tests
               ├── workers_to_start.rs   # module file: `mod` lines
               └── workers_to_start/   # the `workers_to_start` concept
                   ├── interface.rs   # WorkersToStartUseCase
                   ├── types.rs   # WorkersAsked
                   ├── use_case.rs   # WorkersToStartUseCaseImpl
                   └── use_case_test.rs   # the use case's tests
   ```

   `lib.rs`: `pub mod inbound; pub mod outbound; #[cfg(test)] mod cases;` and the flat `pub use` of SchedulerPort,
   JobCount, JobNumber, WorkerCount, SchedulerFailure, SchedulerError, Spread, SchedulerPoint, WorkersAsked (use
   cases, their Impls, factories and fakes stay at their module paths). `scheduler.rs`: adapters and constants
   `pub(crate)`, fixtures behind `cfg(any(test, feature = "fixtures"))`.

2. MOVE THE CODE (moves.tsv, 57 rows: 4 path-only, 10 signature, 20 rewritten, 5 restored-main, 3 from-branch, 15
   left-behind; line 60 of the file is blank)
   Revisions: main = f4ae3bd802, tip = 2a207464c (build 139), W = d2502dca4 (branch claude/wayback-u1-scheduler-port).
   SCHED = crates/ryo/crates/core/src/outbound/scheduler; RUNS = crates/ryo/crates/values/src/domain/runs.

   | Source (rev:path:lines) | Destination | Change | What changes |
   |---|---|---|---|
   | tip core/Cargo.toml:21,23,30,35,37,39-40,46-49,52-53; - | Cargo.toml, src/lib.rs, src/outbound.rs | rewritten (3) | as step 1 |
   | tip core/src/cases.rs | src/cases.rs | path-only | the case harness, `#[cfg(test)]` |
   | main SCHED.rs | src/outbound/scheduler.rs | path-only | adapters `pub(crate)`, errors, factory, interface, types, fixtures |
   | main SCHED/interface.rs | interface.rs | restored-main | `SchedulerPort` with `run`; `run`'s doc gains: one thread per worker within a run; limits (a) per run, (b) nested work may run another worker's loop, (c) closures dropped by the caller |
   | tip SCHED/interface.rs:9-13 | interface.rs | signature | `on_owner(&self, &mut (dyn FnMut() + Send))` kept (M19) with its doc; the default body (:11-13) goes: every adapter and fake answers it |
   | tip SCHED/types.rs | types.rs | signature | opaque JobCount, JobNumber, WorkerCount; gains `SchedulerFailure`, `SchedulerPoint` |
   | - | constants.rs | rewritten | the outcome names `RAN`, `NO_WORKERS`, `UNAVAILABLE` as `pub(crate) const` `OutcomeName` items (ledger L3) |
   | tip SCHED/errors.rs | errors.rs | signature | `Unavailable { reason: SchedulerFailure }`; `NoWorkers` unchanged |
   | main SCHED/factory.rs | factory.rs | restored-main | `rayon(WorkerCount, I)`, `rayon_over(P, I)`, `sequential(I)`, each `-> impl SchedulerPort` |
   | main SCHED/adapters.rs | adapters.rs | rewritten | three `pub(super) mod` lines: rayon, rayon_over, sequential |
   | main SCHED/adapters/rayon.rs | same | path-only | `pub(crate) mod adapter; #[cfg(test)] mod adapter_test;` |
   | main SCHED/adapters/rayon/adapter.rs:1-34,41-90 | rayon/adapter.rs | rewritten | main's adapter: the owning pool, `refused` (cfg test), `run` (one `scope.spawn` per worker draining one AtomicU32 queue; claim with fetch_update only below count, retaining MAX on exhaustion), `built` answers `SchedulerFailure`; `over` leaves for rayon_over; `Debug` written by hand as main's `Pool` (`Instruments` has no `Debug`) |
   | tip SCHED/adapters/rayon/adapter.rs:50-66 | rayon/adapter.rs | rewritten | the `on_owner` override (M19): thread 0 directly when `current_thread_index() == Some(0)`, `install` on a one-thread pool, `broadcast` to worker 0 otherwise; the broadcast mutex locked with `.lock().unwrap_or_else(PoisonError::into_inner)` (decision 8) |
   | tip SCHED/adapters/rayon/adapter_test.rs | same | signature | `SchedulerFailure`; runs the contract over `rayon(WorkerCount::from(n), kit)` at n = 1, 2 and 10 |
   | main SCHED/adapters/rayon.rs | rayon_over.rs | path-only | module file copied for the new directory |
   | main SCHED/adapters/rayon/adapter.rs:10-18,35-40,49-77 | rayon_over/adapter.rs | rewritten | `SchedulerRayonOverAdapter` over the caller's pool (`Pool(Box<dyn AsRef<ThreadPool> + Send + Sync>)`), the same exhaustion-checked `run` loop; never builds or copies the pool; `Debug` by hand |
   | tip SCHED/adapters/rayon/adapter.rs:50-66 | rayon_over/adapter.rs | rewritten | the same `on_owner` override over the caller's pool, its mutex locked as above |
   | - | rayon_over/adapter_test.rs | rewritten | new: the contract at 1, 2 and 10 threads; jobs run on the caller's pool |
   | main SCHED/adapters/sequential.rs, sequential/adapter.rs, sequential/adapter_test.rs | same | restored-main (3) | the one-thread adapter (25 lines) and its 2 tests; gains `on_owner` (the job once on the calling thread) |
   | main SCHED/fixtures.rs | same | signature | `pub mod fake; #[cfg(test)] pub(crate) mod contract;` |
   | main SCHED/fixtures/contract.rs | same | rewritten | private CASES, pub(crate) fn check(adapter: &(impl SchedulerPort + ?Sized), workers: usize); keeps every_job_runs_once, no_jobs_run_no_job, the peak assert; adds a worker on one thread, closures dropped on the caller's thread, pooled owner zero versus inline caller, a run inside a run job, a panicking job, the `Arc<dyn>` form; only instrumented real adapters run the separate job-point check |
   | W core SCHED/adapters/rayon/adapter_test.rs:38-55,86-108 | fixtures/contract.rs | from-branch | the three `run_from_inside_on_owner_runs_every_job_once_over_{one,two,ten}_workers` rows under their own names |
   | main SCHED/fixtures/fake.rs, fake_test.rs | same | signature (2) | `fails: bool` becomes two fakes, `SchedulerFake` (runs) and `FailingSchedulerFake` (fails), no `FakeOutcome` (F12); `CountingSchedulerFake.blocks: Mutex<Vec<HeapBlocks>>`, one per job of the last run; dhat behind `fixtures`; every fake answers `on_owner` |
   | - | src/inbound.rs, inbound/use_cases.rs, use_cases/spread.rs, use_cases/workers_to_start.rs | rewritten (4) | `mod` lines only |
   | - | spread/interface.rs, spread/types.rs | rewritten (2) | `SpreadUseCase::spread<J, T>(&self, Vec<J>, impl Fn(J) -> T + Sync) -> Result<Spread<T>, SchedulerError>`; `Spread<T> { values: Vec<T> }` |
   | W executor check_session/jobs.rs:1-48 | spread/use_case.rs | from-branch | `SpreadUseCaseImpl<I> { scheduler: Arc<dyn SchedulerPort>, workers: WorkerCount, instruments: I }`: `jobs::run`'s data flow (jobs and slots in Mutexes, `workers.clamp(1, count.max(1))` closures, one `run` per set, answers in job order), entered as `scheduler.spread` only (each adapter enters `scheduler.job`); written to the workspace lints (decision 8): no owner thread id (its one use, the CPU read, is gone), `usize::try_from` and `.get(..)` for the job index, `unwrap_or_else(PoisonError::into_inner)` on the locks, the port's refusal answered with `?`, the three panics (over `u32::MAX` jobs, a job taken twice, a job that did not run) as `assert!`s under `# Panics`; use the explicit boxed return type and scoped zero-row guard in fit.rs MovedSpread, preserving both refusal variants |
   | W executor check_session/jobs.rs:49-89 | spread/use_case_test.rs | from-branch | the two jobs tests over `spread`, plus the active-count row |
   | - | workers_to_start/interface.rs | rewritten | `WorkersToStartUseCase::workers_to_start(&self, WorkersAsked) -> WorkerCount` |
   | tip RUNS/types.rs:21-23 | workers_to_start/types.rs | signature | opaque WorkersAsked, both usize conversions |
   | tip RUNS/service.rs:1-12 | workers_to_start/use_case.rs | signature | `WorkersToStartUseCaseImpl<I> { machine: WorkerCount, instruments: I }`, the old body over `self.machine` |
   | tip RUNS/service_test.rs | use_case_test.rs | signature | the 3 rows, read as `WorkerCount` |
   | tip core/benches/performance/scheduler/bench.rs | benches/performance/scheduler/bench.rs | rewritten | `use` lines re-pointed; each factory and `new` given `InstrumentsOff::new()`; benches added for `spread`, `workers_to_start`, `on_owner` |
   | tip core/benches/performance.rs | benches/performance.rs | rewritten | the divan main with the scheduler module only |

   Left behind (15 rows):

   | File or range | Why |
   |---|---|
   | tip RUNS/types.rs:115-121 | `MachineWorkers`, `StartedWorkers` fold into `WorkerCount` (decision 16.3) |
   | tip SCHED/factory.rs | lacks `sequential`; main's restored |
   | tip SCHED/adapters/sequential.rs, sequential/adapter.rs | emptied on the tip; main's restored |
   | main core/src/application/storing/service.rs:80-114 | main's private `spread`, folded into `SpreadUseCase` (decision 16.2) |
   | tip RUNS/constants.rs | `SYNTAX_REJECTED`: the benchmark harness holds it (DECISIONS.md 23.3) |
   | tip SCHED.rs, adapters.rs, adapters/rayon.rs, fixtures.rs, fixtures/contract.rs, fixtures/fake.rs, fixtures/fake_test.rs (7) | built from main's copy |
   | tip RUNS.rs | values' module file; values dissolves |
   | tip SCHED/interface.rs:7-8,14-26 | the tip's `SchedulerPort`; main's restored (`on_owner` from :9-13) |

   Also staying out: tip executor check_session/jobs.rs (replaced by `spread`); the run_clock files,
   `InstrumentsRunCountersAdapter` and `thread_cpu()` (outbound/profile's); `GateKit` (withdrawn).

3. MATCH THE INTERFACE (api.txt, 55 public lines)

   | Section | Items |
   |---|---|
   | USE CASES (16) | `SpreadUseCase` and `spread`; `Spread<T> { values }`; `WorkersToStartUseCase` and `workers_to_start`; `WorkersAsked`; `SchedulerPoint` and its 6 variants (`Spread`, `Run`, `Job`, `OffOwnerJob`, `OnOwner`, `WorkersToStart`); `From<SchedulerPoint> for PointName` |
   | PORTS (20) | `SchedulerPort: Send + Sync + Debug` with `run` and `on_owner`; `SchedulerError` (`NoWorkers`, `Unavailable { reason }`) with `Display` and `Error`; `JobCount`, `JobNumber`, `WorkerCount`; `SchedulerFailure` with `Display` |
   | FACTORIES (19) | `SpreadUseCaseImpl<I>` with `new(Arc<dyn SchedulerPort>, WorkerCount, I)` and its `impl<I: Instruments> SpreadUseCase`; `WorkersToStartUseCaseImpl<I>` with `new(WorkerCount, I)` and its `impl<I: Instruments>`; `factory::rayon<I>`, `factory::rayon_over<P, I>`, `factory::sequential<I>`; behind `fixtures`: `CountingSchedulerFake` (field `blocks`) and its impl, `HeapBlocks`, `SchedulerFake` and its impl, `FailingSchedulerFake` and its impl |
   | Derives | write each `[derives: ..]` tag of api.txt as `#[derive(..)]` (including Debug for Spread<T> and both generic services); derive impls are not listing lines; the adapters' `Debug` (which `SchedulerPort` needs) is written by hand, since `Instruments` has no `Debug` |
   | Not public | `impl SchedulerPort for Arc<P>`; a free `spread` or `workers_to_start`; the contract (`CASES`, `check`, cfg test); the adapters; every line under NO LONGER PUBLIC (`ChildCpu` among them; `FakeOutcome` is not written at all) |

4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `factory::rayon<I: Instruments>(WorkerCount, I)` | the worker count (once), the measuring adapter | edges/sdk, edges/cli |
   | `factory::rayon_over<P: AsRef<ThreadPool> + Send + Sync + 'static, I: Instruments>(P, I)` | a pool the caller owns, the measuring adapter | Tastemaker's composition and the benchmark harness (tools/benchmark), handed to the SDK through `WorkerPool::over` |
   | `factory::sequential<I: Instruments>(I)` | the measuring adapter | tests, bench, SDK current_thread replay on main |
   | `SpreadUseCaseImpl<I: Instruments>::new(Arc<dyn SchedulerPort>, WorkerCount, I)` | the scheduler, the started worker count, the measuring adapter | edges/sdk, edges/cli (handed to lint) |
   | `WorkersToStartUseCaseImpl<I: Instruments>::new(WorkerCount, I)` | the machine's worker count (the edge reads the machine), the measuring adapter | edges/sdk, edges/cli |

   `I` is generic, never `dyn`. The port is held as `Arc<dyn SchedulerPort>`, crossed once per set; jobs are boxed
   closures, one indirect call per job (decision 16.4, measured within noise).

   Never built or reached for inside the crate: the machine's core count (no I/O); a clock or CPU timer; a measuring
   adapter or `ryo_profile`; a store or another crate's service; a global or static; a thread-local session (lint's); a
   pool other than the one the factory builds or is handed.

   No flags. The only feature is the test-only `fixtures` (`dep:dhat`, listed in `test-only-features`). No environment
   read in the crate's code (the edge passes the started `WorkerCount`; as at build 139,
   `rayon(WorkerCount::from(0_u32), kit)` builds
   `num_threads(0)`, which rayon sizes from `RAYON_NUM_THREADS` or the cores), no mode or boolean argument, no `cfg`
   switch beyond `test` and `fixtures`.

   | Build 139 mechanism | What replaces it |
   |---|---|
   | F12: `SchedulerFake.fails: bool` | two fakes: `SchedulerFake` and `FailingSchedulerFake` |
   | `on_owner`'s default body (one `run` of one job) | no default: every adapter and fake answers it |
   | `jobs::run` reaching rayon directly in the executor | `SpreadUseCase` over the port |
   | `jobs::run`'s private CPU timer (`cpu_time::ThreadTime`) | none in the crate; `InstrumentsRunCountersAdapter` at `scheduler.off_owner_job` (measuring images only) |
   | `MachineWorkers` and `StartedWorkers` passed per call | the machine's `WorkerCount` given once at `new`; `WorkersAsked` stays the argument |

   Swappable part: the pool and its adapter (rayon, rayon over a given pool, sequential), picked by the edge. Default
   compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 39 rows: 14 carried, 8 restated, 17 new)
   In this crate: 37 rows (the bench among them). Elsewhere: the listing check and the Tastemaker rule. Build 139's
   off-thread CPU rule is outbound/profile's test (`spread_counts_only_the_cpu_of_jobs_off_the_calling_thread`, in its
   tests.tsv). Every adapter test and `SchedulerFake` run
   `contract::check`; `FailingSchedulerFake` runs the refusal rows; `CountingSchedulerFake` runs only its own fake_test
   cases under a testing dhat profiler. The shared check covers unmetered success. Adapter-only point cases drive
   spread and run with one thread-recording kit, comparing event threads with callback threads (tests.tsv).

   | Test | Proves | carried / restated / new |
   |---|---|---|
   | contract (fixtures/contract.rs): `every_job_runs_once`, `no_jobs_run_no_job` | every job once, peak at most workers; an empty run calls no worker | carried |
   | contract: `run_from_inside_on_owner_runs_every_job_once_over_one_worker`, `.._over_two_workers`, `.._over_ten_workers` | a nested run finishes (100 jobs, back on the owner thread) | restated |
   | contract: `a_worker_stays_on_one_thread_for_the_whole_run`, `a_shared_scheduler_runs_every_job_once` (`Arc<dyn>` by deref), `the_closures_are_dropped_on_the_callers_thread`, `on_owner_lands_on_one_thread_every_call`, `run_from_inside_a_run_job_runs_every_job_once` (1, 2, 10 workers), `a_panicking_job_reaches_the_caller`, `run_enters_one_job_point_per_job_on_its_thread` (`RecordingInstruments`) | promises 2, 3, 4, 7, 8 and the points | new |
   | rayon adapter (rayon/adapter_test.rs): `succeeds`, `refuses` | the contract over `rayon(WorkerCount::from(n), kit)` at n = 1, 2 and 10; Unavailable, NoWorkers | carried; restated `succeeds` (1 row), `refuses` (2 rows) |
   | rayon adapter: `refuses` row `on_owner_cannot_run_over_a_pool_that_could_not_be_built` | `on_owner` answers Unavailable, never calls the job | new |
   | rayon_over adapter: `succeeds` (1, 2, 10 threads; jobs on the caller's pool), `refuses` (NoWorkers) | the adapter over a handed pool | new |
   | sequential adapter: `succeeds`, `refuses` | the one-thread adapter | carried |
   | fakes (fixtures/fake_test.rs): `succeeds`, `refuses`, `fails` (`FailingSchedulerFake`), `succeeds` (2 rows), `refuses` (1 row), `fails` (1 row); `CountingSchedulerFake` (fixture, no test function) | the fakes keep the contract | carried |
   | fakes: `fails` row `on_owner_fails_when_the_fake_was_told_to_fail` | `FailingSchedulerFake.on_owner` answers Unavailable | new |
   | spread (spread/use_case_test.rs): `a_set_of_jobs_is_one_port_call_and_answers_in_admission_order`, `an_empty_set_is_one_call_with_no_jobs` | one `run` per set, job order | restated |
   | spread and tests/spread_allocations.rs: `spread_hands_run_the_active_worker_count`, `spread_answers_the_ports_refusal` (`FailingSchedulerFake`), `spread_allocates_once_per_set` (isolated dhat testing profiler and global allocator, fixed workers, prebuilt inputs; compare total_blocks deltas) | the active count; no panic; O(1) allocations per set | new |
   | workers_to_start: `succeeds` (3 rows) | sizing | carried |
   | points: `scheduler_enters_every_point` (tests/points.rs, `RecordingInstruments::new()`) | every point entered and left (N42) | new |
   | bench: `scheduler workload (divan: run over rayon, rayon_over, sequential with 64 jobs; spread; workers_to_start; on_owner)` | builds and runs again; no `thread_cpu` bench (the crate reads no clock) | restated |
   | elsewhere: `listing: the port takes no settings` (checks, every gate); `tastemaker: one-place-spreads-jobs` | promises 5, 6 | new |

6. PROFILE
   TAKES INSTRUMENTS: `SpreadUseCaseImpl::new`, `WorkersToStartUseCaseImpl::new`, `factory::rayon`,
      `factory::rayon_over`,
      `factory::sequential`, each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn); the edge
      hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `scheduler.spread` (`Spread`); `scheduler.run` (`Run`); `scheduler.job` (`Job`) (per step);
      `scheduler.off_owner_job` (`OffOwnerJob`); `scheduler.on_owner`
      (`OnOwner`); `scheduler.workers_to_start` (`WorkersToStart`). Build 139's clocks: every job runs inside one
      `scheduler.job` entered by the adapter on the job's thread, while the calling thread holds `scheduler.spread` or
      `scheduler.run` open. Each run captures its caller; OffOwnerJob wraps only callbacks off that caller. Guards
      leave on return, refusal and unwind. Run reports jobs in and supplied closures out.
      Spread and both job points report zero rows.
   Check the six names via ryo_measure::instruments::fixtures::tool_contract::reports_every_point on this kit’s events.
   Real adapters check an empty worker slice first even on a failed pool. FailingSchedulerFake always refuses.
   Pooled TLS sessions enter worker zero; inline replay stays on main. SDK try_default uses one pool’s actual count.
   OUTCOMES: `instruments.outcome(point, OutcomeName)`, each a constant in constants.rs: at `scheduler.run`,
      `scheduler.on_owner` and `scheduler.spread`: `ran`, `no_workers`, `unavailable`
   NOT MEASURED AT A POINT: per element, measured out of process by crate:
      `spread`: one answer put in its slot in job order: none: per-element
      `run`: the atomic fetch of the next job number: none: per-element
   SWAPPABLE PARTS: the pool and its adapter (rayon, rayon over a given pool, sequential): the edge picks a factory
      (`rayon_over` takes the pool itself) and hands `Arc<dyn SchedulerPort>` to the use case and lint
   OWNS: P11 thread utilisation: `worker_cpu` is `InstrumentsRunCountersAdapter`' reading at
      `scheduler.off_owner_job` (measuring images only; 0 with `InstrumentsOff`).
      The collector reads per-thread CPU at exit and reports `P11-utilisation`.
   BENCH: benches/performance.rs (divan, harness = false) through the public `new` and factories with
      `InstrumentsOff::new()` and the fixtures: `run` (64 jobs on each adapter); `spread` (64 jobs over each adapter);
      `workers_to_start`; `on_owner` (rayon and sequential), each at N and 4N printing ns-per-element,
      ns-per-element-4n, growth-percent
   LANDING GATE:
      `scheduler.job` (per job, per file-shard, project-shard, admission or delivery chunk): +0.2% instructions or
      less against build 139 on fastapi and dagster,
         with InstrumentsOff.
   MAY IMPORT: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"]
      (RecordingInstruments, reports_every_point)
   DONE WHEN: I10, I11, I12

7. HOLD THE PERFORMANCE

   | Perf gain | Where | Depends on |
   |---|---|---|
   | row 54: per-worker memory budget, divisor = the set's active count min(workers, jobs), made and dropped inside each job | `SpreadUseCaseImpl::spread` hands `run` `workers.clamp(1, count.max(1))` closures | `WorkerCount` given once (`rayon(workers, kit)`, `SpreadUseCaseImpl::new`); the port takes no settings |
   | row 13: many workers sharing a frozen prepared set (upgrades.md section 4, first build) | `run`'s closures borrow (`+ '_`): jobs need not be owned or `'static` | `run(&self, &mut [Box<dyn FnMut(JobNumber) + Send + '_>], JobCount)` |

   Mechanisms not to change (mechanisms.md): M19 (`on_owner` on the pool's owner thread, as build 139 has it), M33
   (`spread`, `workers_to_start`, boxed closures: build 139's `jobs::run`, one definition), M37 (cross-file work spread
   only for a large cohort: project's rule, unchanged).

   How each success criterion is measured (all Integrator):

   | Criterion | Command (section 5) | Workload |
   |---|---|---|
   | G1 | `PRICE_BY_CRATE=1 MECH_PROJECT=<p> ... price-root-split.py scheduler-gate` (traces from price-line-run.py with `PRICE_COMPARE_TAG=scheduler-gate`) | fastapi dagster hono ripgrep root |
   | G3 | `price-malloc-calls.py scheduler-gate <p>` | fastapi dagster hono ripgrep root |
   | G4 | `nm --defined-only` over the four images | tm vec vec_ts vec_rust |
   | ten-worker wall and heap | the gate's gate-window.py and gate-compare.py (gate-outcome.md section 8.1) | the eight benches |
   | growth | `cargo bench ... --sample-count 3` | the crate's bench at N and 4N |

   | Benchmark | Proves | Command | Who |
   |---|---|---|---|
   | `benches/performance.rs` (divan) | `run`, `spread`, `workers_to_start`, `on_owner` over each adapter, linear growth; Asymptote `performance/scheduler` lock; it builds (it did not build on the tip) | `cargo bench -p idiomatic-sh-ryo-scheduler --bench performance --no-run`, then `-- --sample-count 3` (prints the three growth measures per bench) | Builder compiles (`cargo check --all-targets`), Integrator runs |
   | the three linter benches, ten workers (gate window) | the port route holds the ten-worker wall and heap; the harness's pool reaches `rayon_over` | `bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate<rev> b139=$R new=<images>@<rev>"`, then `python3 -IB $E/build/tm-int/scripts/gate-compare.py gate<rev>` (gate-outcome.md section 8.1); exit 0, no cell FAILs | gate |
   | linter parity (12,770, 2,644 and 1,015 cases) | every job runs once: scores equal build 139's | `python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py` | gate |
   | 12-workload findings | findings unchanged | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh <rev> --images $OUTDIR` (exits 0, every step PASS) | Integrator per layer, gate |
   | price-line instructions by crate | G1 total within +0.2%; exclusive scheduler within +0.2% at or above the 1% floor | `price-root-split.py` lines of section 5 (traces from price-line-run.py with `PRICE_COMPARE_TAG=scheduler-gate`) | Integrator |
   | price-malloc-calls | G3, within +0.5% | `price-malloc-calls.py` lines of section 5 | Integrator |
   | G4 | no test-only symbol | `nm --defined-only` over the four images | Integrator |
   | allocation test | O(1) allocations per set, none per job | `cargo test -p idiomatic-sh-ryo-scheduler --features fixtures spread_allocates_once_per_set` | Integrator |
   | Tastemaker replay image (`tm --tm-batch`), ten workers | the Tastemaker workload's ten-worker cell through the new SDK, at build 139 within its floor (floor measured first) | the gate window | gate |
   | the benchmark crate's own scheduler port (`benchmark::outbound::scheduler::factory::threads()`) | not this crate (decision 16.5) | - | - |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-scheduler` | package idiomatic-sh-ryo-scheduler, library ryo_scheduler, at crates/outbound/idiomatic-sh-ryo-scheduler |
   | `nu-hex-scheduler` | nu-hex 0.4.0 layers inside the crate |
   | `internal-package-allowlist` | the crate's Cargo.toml: `allowed-packages = ["idiomatic-sh-ryo-measure"]` |
   | `port-takes-no-settings` | its scenario `scheduler-tells-its-worker-count` (glob `**/src/outbound/*/interface.rs`, unchanged at the new path) |
   | `one-place-spreads-jobs` | client-at-adapter: only an adapter names rayon (drafted in sheet 5t) |
   | `test-only-features` | `idiomatic-sh-ryo-scheduler/fixtures` (drafted in sheet 5t) |
   | shared rules that reach it | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`, `factory-calls`, `no-sync-in-public-api`, `no-default-trait-methods`, `use-case-methods` |

## 4. Checklist

"outputs" = `python3 $C/checks/profiling.py outputs /tmp/ryo_scheduler-profile --crate ryo_scheduler` prints nothing for
the line's measure (Integrator). Lines marked n/a: profiling.md section 3 gives `n` for scheduler.

| Line | This crate's pass condition | How to verify | Who |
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
| C4 | injected types generic; env trait past three deps | `SpreadUseCaseImpl<I>` holds `Arc<dyn SchedulerPort>`, a count and `I`; `WorkersToStartUseCaseImpl<I>` a count and `I` | Builder |
| C5 | `dyn` only once per call or file | `Arc<dyn SchedulerPort>` per set; boxed jobs per job (decision 16.4) | Builder |
| C6 | only edges name concrete implementations | adapters `pub(crate)` | Integrator (`tm check`) |
| C7 | a fixture implements each port in a few lines; a fake drives a test | `SchedulerFake`, `FailingSchedulerFake`, `CountingSchedulerFake` | Builder |
| D1 | spec matches namespace | `nu-hex` for outbound (`nu-hex-scheduler`) | Integrator (`tm check`) |
| D2 | every file a concept dir plus primitive name | `python3 $C/checks/check-files.py $C` prints nothing; the tree of step 1 | Builder |
| D3 | behaviour one trait in interface.rs, impl in the role file, no I/O in domain | use cases in `inbound/use_cases/*/{interface,use_case}.rs`; no domain concept | Builder |
| D4 | no file over the length rule, no catch-all names | names of step 1 | Integrator (`tm check`) |
| D5 | imports only what directions allow | `python3 $C/checks/check-graph.py`; IMPORTS `measure` = MAY IMPORT | Builder |
| E1 | no open tm-entries.md section 5.15 row | V65 FIXED | Builder |
| E2 | `crate-scheduler` and spec entry exist at the new path | step 8 entries; `tm check crates/ryo` | Integrator |
| E3 | rules hard-coding old paths have new versions | `port-takes-no-settings` glob holds at the new path | Builder |
| E4 | new rules relied on are drafted | `one-place-spreads-jobs`, `test-only-features`, section 10 rules in tm-entries.md | Builder |
| F1 | every live gain names a listing item | step 7 table (rows 54, 13) | Builder |
| F2 | hot data stays in the store | no cells | Builder |
| F3 | allocation tests where hot data is touched | `spread_allocates_once_per_set` | Integrator |
| F4 | PERF names cells, bar rule, G1, improvements | section 2 tables ("none of its own", row 13's cells named) | Builder |
| G1 | benchmarks reaching the crate still build | `cargo bench -p idiomatic-sh-ryo-scheduler --bench performance --no-run`; benchmarks/sheet.md part 5 (e) | Integrator |
| G2 | stderr keys and events the gate reads still produced | `worker_cpu` from `InstrumentsRunCountersAdapter` at `scheduler.off_owner_job` in the measuring images | Integrator |
| H1 | "Owns" is one thing | numbered jobs on worker threads | Builder |
| H2 | each lever changeable inside this crate | row 54 uses the active count; borrowed closures carry the shared set for row 13 | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 $C/checks/check-workorders.py $C` prints nothing for scheduler | Builder |
| I2 | moves.tsv covers every file | `python3 $C/checks/coverage.py` 0 failures | Builder |
| I3 | tests.tsv carries every old test or says why | step 5 | Builder |
| I4 | DONE WHEN commands run as written, results stated | section 5 | Builder |
| I5 | contracts compile together | stub workspace `cargo check` 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `python3 $C/checks/check-quotes.py` | Builder |
| J2 | no trait without a fate | `python3 $C/checks/check-ledger.py` | Builder |
| J3 | spec matches listing | spec.md section 5 against api.txt | Builder |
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
| N12 | instructions P13, G1, `PRICE_BY_CRATE=1` command | price-root-split.py lines of section 5 | Integrator |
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
| N31 | session counters P32 | `worker_cpu` still printed under build 139's name by `InstrumentsRunCountersAdapter` in the measuring images | Integrator |
| N32 | node counters P33 | n/a: counts no node runs | - |
| N33 | rows in and out P34 | outputs: counts rows carry `rows_in`, `rows_out` | Integrator |
| N34 | outcomes P35 | OUTCOMES line of step 6; outputs counts rows | Integrator |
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
| N48 | run counters read through the adapter only | build 139's `child_cpu`/`worker_cpu` read by `InstrumentsRunCountersAdapter` at `scheduler.off_owner_job`; 0 with `InstrumentsOff` | Integrator (`gate-compare.py` phase keys, measuring images) |
| N49 | every crossed constructor takes `I: Instruments` | both `Impl::new` and the three factories | Builder |
| N50 | `SchedulerPoint` enum and `From<SchedulerPoint> for PointName` | api.txt USE CASES; POINTS line | Builder |
| N51 | no point in a per-element loop | NOT MEASURED AT A POINT lines | Builder |
| N52 | every part worth swapping is injected | SWAPPABLE PARTS line | Builder |
| N53 | no engine crate names a real tool or times itself | Cargo.toml has no ryo_profile, no cpu-time; `cargo tree` prints 2 (section 5) | Integrator |
| N54 | zero cost off: product and gate pass `InstrumentsOff` | G1 lines of section 5; edges compose | Integrator |
| N55 | per-step points have landing-gate lines | LANDING GATE line for `scheduler.job` | Builder |
| N56 | PROFILE item complete | `python3 $C/checks/profiling.py static outbound/scheduler` prints nothing | Builder |
| N57 | IMPORTS names measure | sheet IMPORTS `measure` = MAY IMPORT | Builder |
| N58 | no withdrawn profiling design | profiling.py static | Builder |
| N59 | crate in every per-crate measure's output | outputs prints no `MISSING` line | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-scheduler --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | normalized listing plus real-crate caller probes and full listing match api.txt (55 lines) | see B2 below | normalized diff is empty; real probes compile; the full listing matches |
| B3 | workspace lints and every test that reaches no stub body passes | `cargo clippy -p idiomatic-sh-ryo-scheduler --all-targets --all-features -- -D warnings` then `cargo test -p idiomatic-sh-ryo-scheduler --features fixtures --no-fail-fast` | none ignored; each test that panics at a stub's `todo!()` is listed by name as STUB-GAP in build-notes.md |
| B4 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static outbound/scheduler` | prints nothing |

```bash
# B2: list the built crate's public items (with the test-only fixtures feature) and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-scheduler --features fixtures -sss > /tmp/ryo_scheduler.api && \
  python3 $C/checks/listing-diff.py ryo_scheduler /tmp/ryo_scheduler.api
```

For B2 compile fit.rs as tests/fit.rs against the real crate with B1. Inspect the unnormalized listing for paths,
lifetimes, generic bounds, conditional Debug, field visibility and conversions.

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv row in this crate passes against the real crates | `cargo test -p idiomatic-sh-ryo-scheduler --features fixtures` | exits 0; enclosing tests and isolated allocation binary pass; apply S3 for fixture, divan and external rows |
| I2 | the restored bench builds | `cargo bench -p idiomatic-sh-ryo-scheduler --bench performance --no-run` | exits 0 |
| I3 | the crate imports one Ryo crate, measure | `cargo tree -p idiomatic-sh-ryo-scheduler --edges normal --depth 1 \| grep -c 'idiomatic-sh-ryo'` | prints 2 (itself and idiomatic-sh-ryo-measure) |
| I4 | one place spreads jobs: no other engine crate depends on rayon | see I4 below | no engine request-job scheduler outside this crate; review thread-spawn matches in context |
| I5 | build 139's private job runner is gone | see I5 below | prints nothing |
| I6 | Tastemaker passes on the crate | `tm check crates/ryo` | passes crate-scheduler, nu-hex-scheduler and the allowlist with no new violation |
| I7 | instructions within +0.2% of build 139 (gate G1) | see I7 below | total within +0.2%; exclusive scheduler within +0.2% on workloads where it accounts for at least 1% of total Ir |
| I8 | allocator calls within +0.5% of build 139 (gate G3) | see I8 below | prints allocator calls within +0.5% on each workload |
| I9 | no test fake in a release image (gate G4) | see I9 below | prints 0 |
| I10 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-scheduler --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I11 | the crate appears in every per-crate measure | `benchmark-collector profile crate:ryo_scheduler --by-crate --observers all --out /tmp/ryo_scheduler-profile` | exits 0 and writes /tmp/ryo_scheduler-profile/by-crate.json |
| I12 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/ryo_scheduler-profile --crate ryo_scheduler` | prints nothing |

```bash
# I4: engine manifests: only scheduler declares Rayon. Edge composition builds the supplied pool.
git grep -l -E '^rayon' -- 'crates/ryo/crates/domain/*/Cargo.toml' 'crates/ryo/crates/application/*/Cargo.toml' \
  'crates/ryo/crates/outbound/*/Cargo.toml' 'crates/ryo/crates/inbound/*/Cargo.toml' \
  | grep -v -E 'idiomatic-sh-ryo-scheduler/'
# Review production engine thread spawns for request-job scheduling outside the scheduler.
rg -n 'thread::(spawn|scope|Builder)|[.]spawn(_scoped)?[(]' crates/ryo/crates/{domain,inbound,outbound,application}
# I5: no private runner file, module declaration, import or local call under the engine.
rg --files crates/ryo | rg '/check_session/jobs(/mod)?[.]rs$'
rg -n 'mod +jobs *;|check_session::jobs|jobs::run\b' crates/ryo
# I7: instruction counts by crate on each gate workload (traces from price-line-run.py with
# PRICE_COMPARE_TAG=scheduler-gate), compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py scheduler-gate
done
# I8: allocator calls on each gate workload, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py scheduler-gate $p
done
# I9: count test-only symbols in the four lint images.
nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust \
  | grep -cE 'CountingSchedulerFake|Crossings|CountingStore|dhat'
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add a public item, or the blanket `impl SchedulerPort for Arc<P>` |
| add an owner-thread method beside `on_owner`, or give `on_owner` a default body |
| change `run`'s signature or make it generic (decision 16.4) |
| make `spread` or `workers_to_start` a free function again, or take the scheduler or a worker count in a use-case method |
| drop the sequential adapter or a fake; add a `FakeOutcome` or a `fails` flag (F12) |
| import a Ryo crate other than measure; read the machine (no I/O) in the crate |
| time, count or trace anything outside the injected adapter (no CPU timer, no cpu-time); import `ryo_profile`; build an adapter or a tool inside the crate |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| use `Option` in a public signature or a bare primitive; silence a lint or check in any form (`#[allow]`, `#[expect]`, an allow list) |
| touch any file outside this crate's folder, the files moves.tsv names, and build-notes.md (BUILD.md section 7); edit a contracts page (write a wrong instruction's fix in build-notes.md and carry on) |
