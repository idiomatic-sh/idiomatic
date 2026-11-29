# outbound/scheduler: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.156)

Brief: briefs/rereview.md. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md (M19, M33), checks/review-prechecks.md,
dataflow.md, leaks.md, gate-outcome.md, stub-compile.md, this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv,
tests.tsv; code read-only at 2a207464c, f4ae3bd802, d2502dca4 in /workspaces/idiomatic-public-benchmark.
Scripts run from the contracts folder: check-plain, check-types, check-quotes, check-graph, check-di, check-files,
check-workorders, coverage, tests-coverage, leaks, dataflow, decisions, check-ledger. stub-workspace.py and cargo were not run
(brief). A4, A5, B4, I5 and K3 are judged from stub-compile.md and from reading: its last recorded result (0 errors,
0 warnings, file time 01:39 on 29 Nov) predates the MOVE 29 Nov lines of this listing (`on_owner`, `Spread`, `ChildCpu`,
api.txt time 02:49) and this review's lines, so for those lines the verdict is a reading, and the reconcile pass's stub
compile and probe decide it.

What changed, in one paragraph. `spread` and `workers_to_start` were free functions (the first under PORTS, taking the
scheduler and the worker count on every call; the second under FACTORIES, building no adapter). They are now the use cases
`SpreadUseCase::spread` and `WorkersToStartUseCase::workers_to_start`, built at the edge by `SpreadUseCaseImpl::new(Arc<dyn
SchedulerPort>, WorkerCount)` and `WorkersToStartUseCaseImpl::new(machine: WorkerCount)`, in
`src/inbound/use_cases/{spread, workers_to_start}/`; the owner's accepted picks (decisions 2 and 3: public, here, those
names) stand, only their surface is the use-case form. `on_owner` (kept by M19) is a required method with no default body,
so the rayon, rayon_over and sequential adapters and both fakes answer it, and the work order now carries the tip's rayon
override into both rayon adapters instead of leaving it behind. `spread` keeps build 139's CPU clock (M33) through a private
`thread_cpu` over `cpu-time`. Every derive and trait impl the built crate will have is an impl line. The work order's
contradictions with M19 and M33 are gone, and its gate line is three commands.

## The checks

| Check | Before | Fix | After |
|---|---|---|---|
| A1 | PASS: api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | none | PASS: api.txt sections at lines 28, 47, 95, 127 |
| A2 | FAIL: api.txt:42 (before) the free `ryo_scheduler::spread` under PORTS, neither a port nor a use case; :48 the free `workers_to_start` under FACTORIES | both are use cases, one trait and one method each (`SpreadUseCase::spread`, `WorkersToStartUseCase::workers_to_start`); `Spread`, `ChildCpu`, `WorkersAsked` sit under USE CASES as the types they reach; the free functions are listed gone | PASS: api.txt:29-45 |
| A3 | PASS: `SchedulerPort` is declared here and used by project, lint and the SDK, named in sheet 5 "Types other sheets" | the use cases' users named there too | PASS |
| A4 | PASS (stub-compile.md: the port, its types and their constructors compiled; `JobNumber`, `JobCount`, `WorkerCount`, `SchedulerFailure` have public fields) | the fakes' `impl SchedulerPort` lines added (other crates' tests pass them as the port) | PASS by reading; the reconcile stub compile decides `on_owner` as a required method |
| A5 | PASS: NO LONGER PUBLIC gives each private item its reason (contract cases, adapters, the Arc impl) | the two free functions recorded there as gone (`-- REVIEW 29 Nov`, not written by the stub) | PASS |
| A6 | FAIL: api.txt:48 (before) `workers_to_start` listed as a factory but builds no adapter | it is a use case; FACTORIES holds one factory per adapter (`rayon`, `rayon_over`, `sequential`), the two use cases' `Impl::new` and the fakes | PASS |
| A7 | FAIL: main's derives (`types.rs:5,9,13`, `errors.rs:4`, `fake.rs:10,38`) and the fakes' `impl SchedulerPort` would be in the built listing but not in api.txt | 57 impl lines added, each derive as on main or the tip (`FakeOutcome`, `ChildCpu`, `SchedulerFailure` derive what their holders need) | PASS for this crate's lines; `impl StructuralPartialEq` that a derived `PartialEq` adds is listed under "Needs other crates" (listing-diff.py) |
| B1 | PASS: check-plain 0 | none | PASS: check-plain 0 |
| B2 | PASS: check-plain 0 | none | PASS: check-plain 0 (`ChildCpu(pub f64)` is a named newtype) |
| B3 | PASS: check-types 0 defined twice for this crate | none | PASS: no scheduler type defined twice (the 3 check-types lines on 29 Nov are execute, screen and ryoql) |
| B4 | PASS: stub compile | derive lines in the stub's `STD_METHODS` forms | PASS by reading |
| B5 | PASS: no layout word | none | PASS |
| C1 | FAIL: api.txt:42 (before) `spread(&(impl SchedulerPort + ?Sized), WorkerCount, ..)` takes the scheduler and the worker count per call; `workers_to_start(asked, machine)` the machine per call | both go in at `new` | PASS: api.txt:96-100 |
| C2 | PASS: check-di prints nothing for the crate | none | PASS |
| C3 | FAIL: as C1, `spread` took two collaborators besides the jobs | `spread(&self, jobs, work)`, `workers_to_start(&self, asked)` | PASS |
| C4 | PASS: no service holds more than three collaborators or another crate's service; the port is held as `Arc<dyn SchedulerPort>` (form C, crossed once per set) | `SpreadUseCaseImpl` holds the port the same way | PASS |
| C5 | PASS: `dyn` only on the port (once per set), the job closures (once per job, decision 4), `on_owner`'s job (once per call) | none | PASS |
| C6 | FAIL: lint names the concrete free function `ryo_scheduler::spread` (inbound/lint/sheet.md:269) | lint holds a `SpreadUseCase` the edge built (needs lint, below) | PASS for this crate; lint's line is under "Needs other crates" |
| C7 | PASS: `spread` tests drive through `SchedulerFake`; a fixture of the port or a use case is a few lines | `spread` tests through `SpreadUseCaseImpl` over a recording fake (tests.tsv) | PASS |
| D1 | PASS: `crate-scheduler`, `nu-hex-scheduler` (tm-entries.md:145-146) | none | PASS |
| D2 | PASS: check-files prints nothing for the crate | new paths under `src/inbound/use_cases/` | PASS: check-files prints nothing for the crate |
| D3 | FAIL: `src/application/jobs/service.rs` held two free functions and no interface (sheet 5t Files, moves.tsv) | each use case is `interface.rs` + `use_case.rs` (+ `types.rs`, `use_case_test.rs`) | PASS |
| D4 | PASS: no catch-all name, no long file | none | PASS |
| D5 | PASS: check-graph 0; IMPORTS none = MAY IMPORT no Ryo crate | `cpu-time` added to the outside crates in both | PASS: check-graph 0 |
| E1 | PASS: V65, V67 FIXED; tm-violations section 5 lists only fixed fixture fields | none | PASS |
| E2 | PASS: tm-entries.md:145 at `crates/outbound/idiomatic-sh-ryo-scheduler` | none | PASS |
| E3 | PASS: `port-takes-no-settings` globs `**/src/outbound/*/interface.rs`, its scenario uses relative paths (rule.toml:78-89 at 2a207464c) | brief no longer says "re-pointed" | PASS |
| E4 | FAIL: `test-only-features` (tm-entries.md:388) names no scheduler feature though G4 relies on `CountingSchedulerFake` staying out of release; `one-place-spreads-jobs` (tests.tsv) was never drafted | both drafted with intent and globs in sheet 5t | PASS for the draft; the tm-entries.md edit is under "Needs other crates" |
| F1 | PASS: rows 54 (`spread`'s active count) and 13 (`run`'s borrowed closures) name listing items (sheet 7) | none | PASS |
| F2 | PASS: no cell, reader or table crosses this crate | none | PASS |
| F3 | PASS: `spread_allocates_once_per_set`, `CountingSchedulerFake` | none | PASS |
| F4 | FAIL: brief:36-37 gave the ten-worker targets 0.276 / 0.842 / 1.090 / 1.668 s without their cells | "none of its own" stated; each figure names its bench and gate-outcome.md row (fastapi, Django, pandas, dagster ten-worker wall), as programs' and lint's to show | PASS |
| G1 | PASS: the core scheduler bench's names are kept (benchmarks/sheet.md:344) | none | PASS |
| G2 | PASS: `Spread.child_cpu` (api.txt) keeps `worker_cpu`; sheet 8's row still said the clock moved to the callers | that row marked superseded (M19, M33) | PASS |
| H1 | PASS: "Running a set of numbered jobs on workers" | none | PASS |
| H2 | PASS: how a set is handed out lives in the adapters and `spread`; rows 54 and 13 are levers of store and programs | none | PASS |
| I1 | FAIL: check-workorders brief.md:50; brief:16 "spread, no CPU clock" and the DO NOT "put a CPU clock in spread" contradicted the M33 header (brief:2); moves.tsv rows left `on_owner` and the rayon override behind against M19 | gate line made commands; work order and moves.tsv follow M19 and M33 | PASS: check-workorders prints nothing for the crate |
| I2 | PASS: coverage 0 failures | the `bench_support.rs` clock is cited in the `jobs.rs` row, not claimed (execute's row owns the file) | PASS: coverage 0 failures |
| I3 | FAIL: tests.tsv:14-16 renamed d2502dca4's rows and described them without `on_owner`; no row held `on_owner` on sequential, the fakes or a refused pool | rows under their own names through `on_owner`, run by every adapter and fake; new rows: `on_owner` on one thread, two refusal rows, off-thread CPU | PASS |
| I4 | FAIL: brief:50 "gate-nocopy.md G1, G3, G4 lines .. print PASS" is prose | `price-root-split.py`, `price-malloc-calls.py`, `nm .. | grep -cE ..` with paths, values and expected results | PASS |
| I5 | PASS: stub-compile.md 0 errors 0 warnings (before the MOVE lines) | none | PASS by reading; reconcile compiles |
| J1 | PASS: check-quotes 0 | none | PASS: check-quotes 0 |
| J2 | PASS: check-ledger 0 | none | PASS |
| J3 | FAIL: summary.md:34-37 showed `spread` returning `Vec<T>`, no `on_owner`, and a doc line for the dropped Arc impl | summary rewritten to the listing (use cases, `on_owner`, `Spread`, fakes, promise 7) | PASS |
| K1 | PASS: dataflow.dot holds the port and the factories; `spread` was no node kind | the use cases, their `Impl`s and `new`s are nodes with implements edges | PASS (dataflow.dot cluster_ryo_scheduler) |
| K2 | PASS: dataflow.py printed no scheduler failure | none possible inside this crate | FAIL until the edges and lint change: 4 failures, all a composition or a caller (`ryo_cli::resources::run` composes the free `workers_to_start`; `SpreadUseCase`, `WorkersToStartUseCase` unreached; path a step 1). The other 10 failures on 29 Nov are other crates' |
| K3 | PASS: stub-compile.md section 1 | none | PASS by reading; the probe's compositions need the edges' lines below |
| L1 | PASS: leaks.py 0 for the crate | none | PASS |
| L2 | PASS | none | PASS |
| L3 | PASS: names no relation, kind or word | none | PASS |
| L4 | PASS: reads no benchmark pack | none | PASS |

Fails before: A2, A6, A7, C1, C3, C6, D3, E4, F4, I1, I3, I4, J3 (13). Fails after: K2 (waits on the lines below).

## Needs other crates (for the reconcile pass)

1. **inbound/lint**: hold the spread use case: `LintEnv` gains `type Spread: ryo_scheduler::inbound::use_cases::spread::interface::SpreadUseCase`
   and `LintPorts` a `spread: E::Spread`; sheet.md:269 calls `self.spread.spread(jobs, work)`, not the free
   `ryo_scheduler::spread` (C6). api.txt:226-227 still says `on_owner` is dropped (review B5); M19 keeps it and lint calls it.
2. **edges/sdk, edges/cli**: compose `WorkersToStartUseCaseImpl::new(machine)` and call `.workers_to_start(asked)` where
   they called the free `workers_to_start`; build `SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers)` for lint
   (cli api.txt:54, sdk api.txt:190 use lines).
3. **checks/dataflow_paths.py**: the compositions (lines 51, 134, 326) call the two `Impl::new` and the use cases, so K2's
   four scheduler failures clear.
4. **tm-entries.md**: add the `one-place-spreads-jobs` entry drafted in sheet 5t and `idiomatic-sh-ryo-scheduler/fixtures`
   to `test-only-features`' `features` (line 388).
5. **checks/listing-diff.py**: drop `impl StructuralPartialEq for ..` (added by every derived `PartialEq`) from the built
   side, or every listing with a derived `PartialEq` lists it.
6. **application/execute**: api.txt:190 names `SchedulerPort::run` as `jobs::run`'s successor; M33's "the same helper" is
   `SpreadUseCase::spread`, for any shard set that collects answers in order.
7. **application/project**: sheet.md:815-816 says `on_owner` goes with review B5; M19 keeps it (project still calls only `run`).
8. **tm-violations.md** section 4 line 208 says the scheduler drops `on_owner`'s default: it keeps the method, without the
   default. **ledger.tsv** rows 38 and 197 give the benchmark crate's `SchedulerPort` to outbound/scheduler; decision 5
   gives it to the benchmarks sheet.

## Owner questions

None. The use-case form of `spread` and `workers_to_start` follows the agreed checklist (A2, C1) and keeps the owner's
accepted picks (decisions 2 and 3: public, here, those names).
