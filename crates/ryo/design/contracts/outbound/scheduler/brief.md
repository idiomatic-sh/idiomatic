DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M19 `on_owner` stays (decision 1). Each is stated in the sheet's decision (its MOVE line) and the listing. M33 (29 Nov, bead .120): `spread` answers `Spread { values, child_cpu }`, build 139's `jobs::run` `(Vec<T>, f64)`, the CPU of jobs run off the calling thread, which the SDK prints as `worker_cpu`.
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.156, review.md): `spread` and `workers_to_start` are use cases (`SpreadUseCase`, `WorkersToStartUseCase`, built by their `Impl::new` at the edge); `on_owner` is a required method every adapter and fake answers; `spread` keeps build 139's clock; derives are listed impl lines. Lines changed by it carry `[changed: REVIEW 29 Nov: <check>: ..]`.

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-scheduler
SHEET: build/ports/stage2/contracts/outbound/scheduler/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 58 rows)  [changed: REVIEW 29 Nov: I1: counts after on_owner kept and the use cases]  [changed: RECHECK 29 Nov: I4: recounted (was 56: the PROFILING 29 Nov run_clock row and the bench row's change since)]
   2a207464c  crates/ryo/crates/core/src/outbound/scheduler/{scheduler.rs, types.rs, errors.rs, adapters/rayon.rs}
                                                                       -> src/outbound/scheduler/ same names   path-only (errors: signature, reason: SchedulerFailure)
   f4ae3bd802 .../scheduler/{interface.rs, factory.rs}                  -> same place                           restored-main (sequential back)
   2a207464c  .../scheduler/interface.rs 9-13                           -> interface.rs                         signature (on_owner kept, M19; no default body)
   2a207464c  .../adapters/rayon/adapter.rs 50-66                       -> adapters/rayon/ and adapters/rayon_over/   rewritten (the on_owner override over each pool)
   f4ae3bd802 .../adapters/sequential{.rs, /adapter.rs, /adapter_test.rs} -> same place                         restored-main
   f4ae3bd802 .../adapters/rayon/adapter.rs                              -> adapters/rayon/ (owning pool) and adapters/rayon_over/ (caller's pool)   rewritten (split, TM V65/V67)
   f4ae3bd802 .../fixtures/{fixtures.rs, fake.rs, fake_test.rs}          -> same place                           signature (FakeOutcome, blocks in JobCount; contract private; both fakes and sequential gain on_owner: the job once on the calling thread)
   f4ae3bd802 .../fixtures/contract.rs + d2502dca4 rayon adapter_test.rs 38-55,86-108 -> fixtures/contract.rs    rewritten (run-inside-on_owner rows, on_owner-one-thread row, one-thread row, drop row, Arc<dyn> row)
   d2502dca4  crates/ryo/crates/executor/src/check_session/jobs.rs        -> src/inbound/use_cases/spread/use_case.rs (+ use_case_test.rs)   from-branch: SpreadUseCaseImpl, its body jobs::run with build 139's CPU sum (M33), the clock read through the kit's RunCounters slot (`self.instruments.run_counters().thread_cpu()`, O8), never a private `thread_cpu`  [changed: RECHECK 29 Nov: N48, N53: was "with the CPU clock (M33; a private thread_cpu written as executor bench_support.rs:3-6)", which `no-local-timing` refuses and item 3's O8 tag already withdrew]
   -          new                                                      -> src/inbound.rs, inbound/use_cases.rs, use_cases/{spread,workers_to_start}.rs, their interface.rs and types.rs   rewritten
   2a207464c  crates/ryo/crates/values/src/domain/runs/{service.rs, service_test.rs, types.rs 21-23}
                                                                       -> src/inbound/use_cases/workers_to_start/{use_case.rs, use_case_test.rs, types.rs}   signature (WorkerCount; machine at new)
   2a207464c  crates/ryo/crates/core/src/cases.rs                         -> src/cases.rs (cfg test)              path-only
   2a207464c  crates/ryo/crates/core/benches/performance/scheduler/bench.rs -> benches/performance/scheduler/bench.rs   rewritten (use lines re-pointed; each factory and `new` given `Kit::all_off()`; benches added for `spread`, `workers_to_start`, `on_owner`, item 9 BENCH)  [changed: RECHECK 29 Nov: G1, N36: was "path-only", which does not build against the factories that take the kit]
   LEFT BEHIND: tip interface.rs 11-13 (on_owner's default body); tip factory.rs and sequential (main's restored);
               executor check_session/jobs.rs (replaced by spread); main storing/service.rs 80-114 (folded into spread);
               values runs types.rs 115-121 (MachineWorkers, StartedWorkers -> WorkerCount); values runs constants.rs (benchmarks 23.4)
2. BUILD TO api.txt (113 public lines: 29 USE CASES, 46 PORTS, 38 FACTORIES, counted by script; `spread` answers `Spread<T>`)  [changed: RECHECK 29 Nov: A7, J3: was "93 public lines, 57 of them derive and trait impls; 17 USE CASES, 46 PORTS, 30 FACTORIES", counted before PROFILING 29 Nov added `SchedulerPoint`, `ThreadCpuClock`, `thread_cpu()` and `GateKit`]. The built crate's
   generated listing must equal it. No `impl SchedulerPort for Arc<P>`. Factories at ryo_scheduler::outbound::scheduler::factory::*;
   use cases at ryo_scheduler::inbound::use_cases::{spread, workers_to_start}::{interface, use_case}::*.  [changed: REVIEW 29 Nov: A1, A2, A7: was 23 lines, no use case]
3. MAY IMPORT: measure (the kit; PROFILING 29 Nov). Outside: rayon, thiserror, cpu-time ([changed: REVIEW 29 Nov: D5: `spread`'s clock, M33]); dhat only behind the `fixtures` feature. Dev: divan, dhat, the crate itself with `fixtures`.  [changed: PROFILING 29 Nov: + measure (idiomatic-sh-ryo-measure, the injected kit); dev: idiomatic-sh-ryo-measure with features ["fixtures"]]  [changed: PROFILING 29 Nov: O8 (decided): `spread`'s `child_cpu` reads the kit's RunCounters slot; cpu-time stays only in the outbound adapter `ThreadCpuClock` (src/outbound/run_clock/adapters/thread_cpu/adapter.rs), RunCounters' real adapter, which `ryo_scheduler::GateKit` composes for the product and gate images; `no-local-timing` (client-at-adapter) holds]
4. TESTS (tests.tsv, 38 rows; 36 in this crate) [changed: RECHECK 29 Nov: I4: recounted, with `scheduler_enters_every_point` and `run_enters_one_job_point_per_job_on_its_thread`]: 15 carried, 7 restated (the 3 run-inside-on_owner rows from d2502dca4 into the contract under their
   own names, 2 spread tests from d2502dca4, 2 tip rayon rows), 14 new (rayon_over 2, one-thread row, Arc<dyn> row, drop row,
   on_owner-one-thread row, 2 on_owner refusal rows, active count, refusal, spread allocations, off-thread CPU, the listing and the
   Tastemaker rows). Every adapter test and both fakes run `contract::check`.  [changed: REVIEW 29 Nov: I3: on_owner rows]
5. PERF TO HOLD: perf rows 54 (PoolBudget divisor = spread's active count, min(workers, jobs), made and dropped inside each job) and 13
   (closures borrow `+ '_`, jobs need not be owned or 'static). Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: G1 instructions in ryo_scheduler and the program total no more than +0.2% against build 139 (fastapi, dagster, hono,
   ripgrep, root); G3 allocator calls no more than +0.5%; G4 no CountingSchedulerFake symbol in the four release images; the
   ten-worker wall cells of the bar table at build 139 or better beyond noise (the Tastemaker check's cell is a floor only, b139 pinned).
   EXPECTED IMPROVEMENTS: none of its own (gate-outcome.md, "the scheduler port": it must not cost, G1 +0.2%). It carries row 13's
   borrowed jobs; row 13's ten-worker wall targets are programs' and lint's to show: fastapi 0.276 s, Django 0.842 s, pandas 1.090 s,
   dagster 1.668 s (gate-outcome.md rows 97, 104, 111, 118).  [changed: REVIEW 29 Nov: F4: each figure now names its cell; "none of its own" stated]
6. TASTEMAKER: crate-scheduler, nu-hex-scheduler, internal-package-allowlist (allowed-packages = []); port-takes-no-settings with its
   scenario scheduler-tells-its-worker-count (its glob `**/src/outbound/*/interface.rs` and the scenario's relative paths hold at the new
   path unchanged); one-place-spreads-jobs and test-only-features for `idiomatic-sh-ryo-scheduler/fixtures` (drafted in sheet 5t).  [changed: REVIEW 29 Nov: E3, E4]
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-scheduler --features fixtures -sss > /tmp/ryo_scheduler.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_scheduler /tmp/ryo_scheduler.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-scheduler --features fixtures        exits 0: the tests.tsv rows whose destination is in this crate pass by name, none ignored (the bench and the Tastemaker rows are checked by their own lines)  [changed: RECHECK 29 Nov: I4: was "(the 24 rows of tests.tsv pass; none ignored)", a stale count]
   cargo bench -p idiomatic-sh-ryo-scheduler --bench performance --no-run   exits 0  [changed: RECHECK 29 Nov: I4: the expected result stated]
   cargo tree -p idiomatic-sh-ryo-scheduler --edges normal --depth 1 | grep -c 'idiomatic-sh-ryo'    prints 2 (itself and idiomatic-sh-ryo-measure)  [changed: PROFILING 29 Nov: + idiomatic-sh-ryo-measure, the injected kit]
   git grep -l -E '^rayon' -- 'crates/ryo/crates/*/*/Cargo.toml' | grep -v -E 'idiomatic-sh-ryo-scheduler/|crates/languages/'    prints nothing
                                                    (one place spreads jobs; corpus drops main's par_iter with its listed stat; the Rust language's
                                                    JobSchedulingPort runs on the caller's pool, decision 16.4)
   git grep -n 'check_session::jobs' -- crates/ryo    prints nothing
   tm check crates/ryo    passes crate-scheduler, nu-hex-scheduler and the allowlist with no new violation
   PRICE_BY_CRATE=1 MECH_PROJECT=fastapi python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py scheduler-gate   ryo_scheduler and the total within +0.2% of build 139 (G1; the same with MECH_PROJECT=dagster, hono, ripgrep, root; traces from price-line-run.py with PRICE_COMPARE_TAG=scheduler-gate, run by the integrator)
   python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-malloc-calls.py scheduler-gate fastapi   allocator calls within +0.5% of build 139 (G3; the same for dagster, hono, ripgrep, root)  [changed: RECHECK 29 Nov: I4: both price scripts at `next/build/one-engine/scripts/` (the old `build/one-engine/scripts/price-malloc-calls.py` does not exist)]
   nm --defined-only "$OUTDIR"/tm "$OUTDIR"/vec "$OUTDIR"/vec_ts "$OUTDIR"/vec_rust | grep -cE 'CountingSchedulerFake|Crossings|CountingStore|CountingAllocator'   prints 0 (G4; OUTDIR is the image directory of build.sh)  [changed: REVIEW 29 Nov: I1, I4: was a prose line]
8. DO NOT: add a public item or the blanket Arc impl; add an owner-thread method beside `on_owner` or give `on_owner` a default body;
   change `run`'s signature or make it generic; make `spread` or `workers_to_start` a free function again; take the scheduler or a
   worker count in a use-case method; drop the sequential adapter or a fake; import a Ryo crate other than measure [changed: RECHECK 29 Nov: N57: was "import a Ryo crate", against item 3's measure]; read the machine (no I/O) in the crate.  [changed: REVIEW 29 Nov: I1: "put a CPU clock in spread" contradicted M33]
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/16-scheduler.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: `SpreadUseCaseImpl::new`, `WorkersToStartUseCaseImpl::new`, `factory::rayon`, `factory::rayon_over`, `factory::sequential`   each `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its environment; the edge hands a clone of its kit (`ryo_scheduler::GateKit` in the product and gate images)
   POINTS: `scheduler.spread` (`Spread`); `scheduler.run` (`Run`); `scheduler.job` (`Job`) (per step); `scheduler.on_owner` (`OnOwner`); `scheduler.workers_to_start` (`WorkersToStart`)
      OUTCOMES (`instruments.outcome(point, OutcomeName(..))`): at `scheduler.run`, `scheduler.on_owner` and `scheduler.spread`: `ran`, `no_workers`, `unavailable` (the answer and the two `SchedulerError` variants)  [changed: RECHECK 29 Nov: N34: each answer that matters is counted at its point]
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      spread: one answer put in its slot in job order: none: per-element
      run: the atomic fetch of the next job number: none: per-element
   SWAPPABLE PARTS: the pool and its adapter (rayon, rayon over a given pool, sequential) -> already: the edge picks a factory (`rayon_over` takes the pool itself) and hands `Arc<dyn SchedulerPort>` to `
   OWNS: P11 (`worker_cpu` through `spread`'s `child_cpu`, read through RunCounters, O8); the real RunCounters adapter `ThreadCpuClock` and `GateKit`
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with `Kit::all_off()` and its `fixtures`: `run` (64 jobs on each adapter); `spread` (64 jobs over each adapter); `workers_to_start`; `on_owner` (rayon and sequential); `thread_cpu` read [changed: RECHECK 29 Nov: N36: every public use case and port call; was "64 jobs on each adapter; `thread_cpu` read"], each at N and 4N printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE:
      `scheduler.job` (per job, at most per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
   MAY IMPORT gains: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"] (RecordingKit, CountingAllocator)
   DO NOT: time, count or trace anything outside the injected kit; import profile_tools; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN:
   cargo bench -p idiomatic-sh-ryo-scheduler --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_scheduler --by-crate --observers all --out /tmp/ryo_scheduler-profile   exits 0 and writes /tmp/ryo_scheduler-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static outbound/scheduler && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_scheduler-profile --crate ryo_scheduler   prints nothing

DECIDED: DECISIONS.md 16.2, accepted 29 Nov (owner: accept all picks for now): spread lives here, public
DECIDED: DECISIONS.md 16.3, accepted 29 Nov (owner: accept all picks for now): workers_to_start moves here; MachineWorkers and StartedWorkers fold into WorkerCount
DECIDED: DECISIONS.md 16.4, accepted 29 Nov (owner: accept all picks for now): jobs stay boxed closures
DECIDED: DECISIONS.md 16.5, accepted 29 Nov (owner: accept all picks for now): the benchmark's and the Rust language's scheduling contracts stay where they are; nothing in this crate moves either way
DECIDED: DECISIONS.md 16.7, accepted 29 Nov (owner: accept all picks for now): the SDK holds Arc<dyn SchedulerPort> and calls by deref; no blanket impl
Not blocking: 16.5 (store importing WorkerCount) is overtaken by store 13.5 (DI 28 Nov: the store imports table only); tm-entries.md
still lists idiomatic-sh-ryo-scheduler in the store's allowlist, which the store's work order removes.
```
