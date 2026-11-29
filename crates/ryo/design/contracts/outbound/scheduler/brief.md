DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M19 `on_owner` stays (decision 1). Each is stated in the sheet's decision (its MOVE line) and the listing. M33 (29 Nov, bead .120): `spread` answers `Spread { values, child_cpu }`, build 139's `jobs::run` `(Vec<T>, f64)`, the CPU of jobs run off the calling thread, which the SDK prints as `worker_cpu`.

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-scheduler
SHEET: build/ports/stage2/contracts/outbound/scheduler/{sheet.md, api.txt, moves.tsv, tests.tsv}  (evidence repository; C below)
1. MOVE (moves.tsv, 49 rows: 7 path-only, 7 signature, 11 rewritten, 5 restored-main, 3 from-branch, 16 left-behind)
   2a207464c  crates/ryo/crates/core/src/outbound/scheduler/{scheduler.rs, types.rs, errors.rs, adapters/rayon.rs}
                                                                       -> src/outbound/scheduler/ same names   path-only (errors: signature, reason: SchedulerFailure)
   f4ae3bd802 .../scheduler/{interface.rs, factory.rs}                  -> same place                           restored-main (on_owner kept, M19; sequential back)
   f4ae3bd802 .../adapters/sequential{.rs, /adapter.rs, /adapter_test.rs} -> same place                         restored-main
   f4ae3bd802 .../adapters/rayon/adapter.rs                              -> adapters/rayon/ (owning pool) and adapters/rayon_over/ (caller's pool)   rewritten (split, TM V65/V67)
   f4ae3bd802 .../fixtures/{fixtures.rs, fake.rs, fake_test.rs}          -> same place                           signature (FakeOutcome, blocks in JobCount; contract private)
   f4ae3bd802 .../fixtures/contract.rs + d2502dca4 rayon adapter_test.rs 38-55,86-108 -> fixtures/contract.rs    rewritten (nested-run rows, one-thread row, Arc<dyn> row)
   d2502dca4  crates/ryo/crates/executor/src/check_session/jobs.rs        -> src/application/jobs/service.rs (+ service_test.rs)   from-branch: spread, no CPU clock
   2a207464c  crates/ryo/crates/values/src/domain/runs/{service.rs, service_test.rs, types.rs 21-23}
                                                                       -> src/application/jobs/service.rs, service_test.rs, outbound/scheduler/types.rs   signature (WorkerCount)
   2a207464c  crates/ryo/crates/core/src/cases.rs                         -> src/cases.rs (cfg test)              path-only
   2a207464c  crates/ryo/crates/core/benches/performance/scheduler/bench.rs -> benches/performance/scheduler/bench.rs   path-only (use lines re-pointed)
   MOVED tip interface.rs 9-13 and rayon adapter.rs 50-66 (on_owner, kept: M19); tip factory.rs and sequential (main's restored);
               executor check_session/jobs.rs (replaced by spread); main storing/service.rs 80-114 (folded into spread);
               values runs types.rs 115-121 (MachineWorkers, StartedWorkers -> WorkerCount); values runs constants.rs (benchmarks 23.4)
2. BUILD TO api.txt (23 public lines: 18 items and 5 fields/variants; 0 USE CASES, 11 PORTS, 12 FACTORIES). The built crate's
   generated listing must equal it. No `impl SchedulerPort for Arc<P>`. Factories at ryo_scheduler::outbound::scheduler::factory::*.
3. MAY IMPORT: no Ryo crate. Outside: rayon, thiserror; dhat only behind the `fixtures` feature. Dev: divan, dhat, the crate itself with `fixtures`.
4. TESTS (tests.tsv, 24 rows): 12 carried (rayon 2, sequential 2, fake 3, contract 2, workers_to_start 1, the counting fake, the bench),
   5 restated (3 nested-run rows from d2502dca4 into the contract, 2 spread tests from d2502dca4), 7 new (rayon_over 2, one-thread row,
   Arc<dyn> row, active count, refusal, spread allocations). Every adapter test runs `contract::check`.
5. PERF TO HOLD: perf rows 54 (PoolBudget divisor = spread's active count, min(workers, jobs), made and dropped inside each job) and 13
   (closures borrow `+ '_`, jobs need not be owned or 'static). Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: G1 instructions in ryo_scheduler and the program total no more than +0.2% against build 139 (fastapi, dagster, hono,
   ripgrep, root); G3 allocator calls no more than +0.5%; G4 no CountingSchedulerFake symbol in the four release images; the
   ten-worker wall cells of the bar table at build 139 or better beyond noise (the Tastemaker check's floor only).
   EXPECTED IMPROVEMENTS: the scheduler port (parked d2502dca4) has no gain of its own and must not cost; borrowed jobs let row 13
   land (ten-worker wall targets 0.276 / 0.842 / 1.090 / 1.668 s, gate-outcome.md).
6. TASTEMAKER: crate-scheduler, nu-hex-scheduler, internal-package-allowlist (allowed-packages = []); port-takes-no-settings with its
   scenario scheduler-tells-its-worker-count (re-pointed to crates/outbound/idiomatic-sh-ryo-scheduler).
7. DONE WHEN (C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts):
   cargo public-api -p idiomatic-sh-ryo-scheduler --features fixtures -sss > /tmp/ryo_scheduler.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_scheduler /tmp/ryo_scheduler.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo test -p idiomatic-sh-ryo-scheduler --features fixtures        (the 24 rows of tests.tsv pass; none ignored)
   cargo bench -p idiomatic-sh-ryo-scheduler --bench performance --no-run
   cargo tree -p idiomatic-sh-ryo-scheduler --edges normal --depth 1 | grep -c 'idiomatic-sh-ryo'    prints 1 (itself only)
   git grep -l -E '^rayon' -- 'crates/ryo/crates/*/*/Cargo.toml' | grep -v -E 'idiomatic-sh-ryo-scheduler/|crates/languages/'    prints nothing
                                                    (one place spreads jobs; corpus drops main's par_iter with its listed stat; the Rust language's
                                                    JobSchedulingPort runs on the caller's pool, decision 16.4)
   git grep -n 'check_session::jobs' -- crates/ryo    prints nothing
   tm check crates/ryo    passes crate-scheduler, nu-hex-scheduler and the allowlist with no new violation
   gate-nocopy.md G1, G3, G4 lines for ryo_scheduler print PASS
8. DO NOT: add a public item or the blanket Arc impl; add an owner-thread method beside `on_owner`; change `run`'s signature or make it
   generic; put a CPU clock in `spread`; drop the sequential adapter or a fake; import a Ryo crate; read the machine (no I/O) in the crate.

DECIDED: DECISIONS.md 16.2, accepted 29 Nov (owner: accept all picks for now): spread lives here, public
DECIDED: DECISIONS.md 16.3, accepted 29 Nov (owner: accept all picks for now): workers_to_start moves here; MachineWorkers and StartedWorkers fold into WorkerCount
DECIDED: DECISIONS.md 16.4, accepted 29 Nov (owner: accept all picks for now): jobs stay boxed closures
DECIDED: DECISIONS.md 16.5, accepted 29 Nov (owner: accept all picks for now): the benchmark's and the Rust language's scheduling contracts stay where they are; nothing in this crate moves either way
DECIDED: DECISIONS.md 16.7, accepted 29 Nov (owner: accept all picks for now): the SDK holds Arc<dyn SchedulerPort> and calls by deref; no blanket impl
Not blocking: 16.5 (store importing WorkerCount) is overtaken by store 13.5 (DI 28 Nov: the store imports table only); tm-entries.md
still lists idiomatic-sh-ryo-scheduler in the store's allowlist, which the store's work order removes.
```
