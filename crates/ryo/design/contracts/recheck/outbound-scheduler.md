# RECHECK 29 Nov: outbound/scheduler

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Beads: ryo-fmx3.1.13.23.4.166.16 (profiling-beads/16-scheduler.md), epic ryo-fmx3.1.13.23.4. Read fresh: api.txt, sheet.md, summary.md, brief.md, moves.tsv, tests.tsv, the locked spec, REVIEW-CHECKLIST.md A-N, PATTERN.md, profiling.md, profiling-beads/BRIEF.md. Scripts run from the contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph, check-workorders, check-quotes, check-ledger, coverage (13719 tip files, 0 failures), leaks (0 leaks), dataflow (0 failures), `profiling.py static outbound/scheduler`: none prints a line for this crate. Stub compile: `STUB_LOCK=<2a207464c Cargo.lock> python3 checks/stub-workspace.py <contracts> <scratch>/stubs` (30 crates, 1064 definitions, 467 impls), then `RUSTFLAGS='-D warnings' cargo check -p idiomatic-sh-ryo-corpus -p idiomatic-sh-ryo-scheduler -p idiomatic-sh-ryo-lint -p idiomatic-sh-ryo-validate -p idiomatic-sh-ryo-probe -p idiomatic-sh-ryo-sdk -p idiomatic-sh-ryo --all-targets --offline` (their dependencies checked with them), before and after the fixes: 0 errors, 0 warnings. `listing-diff.py ryo_<lib> <folder>/api.txt` (the self-check path) prints nothing.

"At build": a line whose script reads the collector's output (`profiling.py outputs`, which exits 2 today: no `by-crate.json` exists before the crate is built) or a gate run (`gate-compare.py`, `price-root-split.py`, G5 `nm`). It passes here when the work order carries the command with its expected result and the points or bench it reads are on the listing and the brief. "(n)": profiling.md section 3 gives `n` for the crate and its note holds.

**Crate result: FAIL on E2.**

| id | result | file:line | note |
|---|---|---|---|
| A1 | PASS | api.txt:28, :61, :109, :151 | USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC in that order |
| A2 | PASS | api.txt:29-59 | FAIL before: `spread` answered `Vec<T>` (PROFILING 29 Nov) while `Spread<T>` and `ChildCpu` stayed listed, reached by no signature; `spread` answers `Spread<T>` again (api.txt:30, fixed, O8) |
| A3 | PASS | api.txt:62, sheet.md:282-286 | `SchedulerPort` used by lint, project and the SDK: the shared crate |
| A4 | PASS | stub compile | every port's trait, types and constructors build; adapters and fixtures compile |
| A5 | PASS | api.txt:151-186 | each private item under NO LONGER PUBLIC with its reason; stub compile |
| A6 | PASS | api.txt:116-118, :148 | one factory per adapter (rayon, rayon_over, sequential, thread_cpu) |
| A7 | PASS | api.txt:33-45, :54-59, :69-107, brief.md:49 | derives and trait impls listed; listing-diff.py in DONE WHEN; derive rule: shared change below |
| B1 | PASS | check-plain.py | prints nothing for the crate |
| B2 | PASS | check-plain.py | prints nothing for the crate |
| B3 | PASS | check-types.py | 909 types, 0 defined twice |
| B4 | PASS | stub compile |  |
| B5 | PASS | sheet.md:385-395 |  |
| C1 | PASS | api.txt:111, :114, :116-118 | scheduler, worker counts, pool and kit go in at `new`/factories |
| C2 | PASS | check-di.py | prints nothing |
| C3 | PASS | api.txt:30, :38, :63-64 | `spread(jobs, work)`, `workers_to_start(asked)`, `run(workers, count)` |
| C4 | PASS | api.txt:110-114 | `SpreadUseCaseImpl<I>` holds `Arc<dyn SchedulerPort>`, a count and `I` (A and C) |
| C5 | PASS | api.txt:63, :110, brief.md:84 | `Arc<dyn SchedulerPort>` per set; boxed jobs per job, decision 16.4 (measured within noise) |
| C6 | PASS | api.txt:149, profiling.md:374 | adapters pub(crate); `GateKit` names its Off types and `ThreadCpuClock` here by O8 (tm-entries.md:647 `product-tools`) |
| C7 | PASS | tests.tsv:9, :29 | `SchedulerFake`, `CountingSchedulerFake` implement the port in a few lines; other crates drive through them |
| D1 | PASS | tm-entries.md:145-146 | nu-hex 0.4.0 (outbound/inbound) |
| D2 | PASS | check-files.py | prints nothing; Files list now names the run_clock files, `SchedulerPoint` and tests/points.rs (sheet.md:302-322, fixed) |
| D3 | PASS | sheet.md:302-322 | use cases in `inbound/use_cases/*/{interface,use_case}.rs`; no domain concept |
| D4 | PASS | sheet.md:302-322 |  |
| D5 | PASS | check-graph.py; sheet.md:386, brief.md:31 | IMPORTS equals MAY IMPORT |
| E1 | PASS | tm-violations.md V65 | FIXED; no open row |
| E2 | FAIL | tm-entries.md:145-147 | the crate's allowlist lacks `idiomatic-sh-ryo-measure` (shared change below) |
| E3 | PASS | brief.md:45-47 | `port-takes-no-settings` glob holds at the new path |
| E4 | PASS | tm-entries.md:612, :389, :646-650 | `one-place-spreads-jobs`, `test-only-features`, section 10 rules drafted |
| F1 | PASS | sheet.md:346-368, brief.md:36-37 | rows 54 and 13 name `spread`'s active count and borrowed jobs |
| F2 | PASS | sheet.md:385-395 | no cells |
| F3 | PASS | tests.tsv:25 | `spread_allocates_once_per_set` (10 and 1,000 jobs) |
| F4 | PASS | brief.md:36-44 | gate cells, bar-cell rule, G1 +0.2%, "none of its own" with row 13's cells named |
| G1 | PASS | moves.tsv:48, tests.tsv:26 | FAIL before: the core scheduler bench row was "path-only", which does not build against factories that take the kit; rewritten with `Kit::all_off()` (fixed) |
| G2 | PASS | api.txt:30-32, brief.md:72 | FAIL before: `worker_cpu` (the `admission` key) had no source once `spread` answered `Vec<T>`; `Spread.child_cpu` restored, read through RunCounters (fixed) |
| H1 | PASS | sheet.md:17-25 |  |
| H2 | PASS | sheet.md:346-368 | rows 54 and 13 land in `spread` alone |
| I1 | PASS | check-workorders.py | prints nothing |
| I2 | PASS | coverage.py | 0 failures |
| I3 | PASS | tests.tsv:3-40, sheet.md:324-345 | main's, the tip's and d2502dca4's rows carried; contract rows for every adapter and fake |
| I4 | PASS | brief.md:49-60, :78-80 | FAIL before: :50 had a stale count, :51 no expected result, :59 a path that does not exist (`/workspaces/ryo-poc-evidence/build/one-engine/scripts/price-malloc-calls.py`); fixed |
| I5 | PASS | stub compile | 0 errors, 0 warnings |
| J1 | PASS | check-quotes.py | 1684 quotes, 0 failures |
| J2 | PASS | check-ledger.py | 0 failures |
| J3 | PASS | summary.md:24-40, :60-80, :98 | FAIL before: summary FACTORIES without the kit, no `ThreadCpuClock`/`GateKit`/`SchedulerPoint`, "depends on no Ryo crate .. spread's clock adds cpu-time"; fixed |
| K1 | PASS | dataflow.dot:105-119 | use cases, port, factories, `ThreadCpuClock implements RunCounters` (n286 -> n185), each impl and kit edge |
| K2 | PASS | dataflow.py | 0 failures |
| K3 | PASS | stub compile | `idiomatic-sh-ryo-probe` 0 errors, 0 warnings |
| L1 | PASS | leaks.py | 0 leaks |
| L2 | PASS | leaks.py | 0 leaks |
| L3 | PASS | leaks.py; sheet.md:17-25 | names no relation, kind or word |
| L4 | PASS | leaks.py, check-graph.py | reads no benchmark pack |
| M1 | PASS | semantic.md:33 |  |
| M2 | PASS | semantic.md:33 |  |
| M3 | PASS | semantic.md:33 |  |
| M4 | PASS | semantic.md:33 | generic jobs: a whole-program phase is one more job set |
| M5 | PASS | semantic.md:33 |  |
| N1 | PASS | brief.md:78-80; brief.md:37-41 | P1-wall from the crate's profile; bar-cell rule holds wall cells |
| N2 | PASS | brief.md:78-80; brief.md:37-41 | P2-cpu from the crate's profile; bar-cell rule holds CPU cells |
| N3 | PASS | profiling.md:231 | (n); it feeds `admission` through `Spread.child_cpu` (N31) |
| N4 | PASS | profiling.md:232 | (n): start-up is sdk, cli, images |
| N5 | PASS | profiling.md:233 | (n) |
| N6 | PASS | at build: brief.md:78-80 | P6-samples |
| N7 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | every point drives the clock slot (off_cpu_ns) |
| N8 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | clock rows per point |
| N9 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | latency keys of the clock rows |
| N10 | PASS | brief.md:72, :79 | P11 owned (`worker_cpu`); per-thread CPU at exit and P11-utilisation from the collector run |
| N11 | PASS | profiling.md:239 | P12 W: applicable; at build: brief.md:79 |
| N12 | PASS | brief.md:58 | PRICE_BY_CRATE=1 command with its +0.2% result (path fixed with :59) |
| N13 | PASS | at build: brief.md:78-80 | P14-inclusive; counts rows carry `calls` |
| N14 | PASS | at build: brief.md:78-80 | P15-cache-misses |
| N15 | PASS | at build: brief.md:78-80 | P16-branch-misses |
| N16 | PASS | at build: brief.md:78-80 | P17: `unsupported` on this host (O5) |
| N17 | PASS | at build: brief.md:78-80 | P18-peak-rss |
| N18 | PASS | at build: brief.md:78-80 | P19-peak-heap; G2 under the bar-cell rule |
| N19 | PASS | at build: brief.md:78-80 | P20-heap-at-peak |
| N20 | PASS | at build: brief.md:78-80 | P21-alloc-calls; G3 +0.5% in PERF TO HOLD |
| N21 | PASS | at build: brief.md:78-80 | P22-alloc-bytes |
| N22 | PASS | tests.tsv:25 | per-file path (a job per file at most): allocations O(1) per set at 10 and 1,000 jobs |
| N23 | PASS | profiling.md:251 | (n): touches no cell |
| N24 | PASS | profiling.md:252 | (n): retained bytes are execute's and the store's |
| N25 | PASS | brief.md:73; at build: brief.md:78-80 | P26 faults from the crate's bench profile |
| N26 | PASS | brief.md:73; at build: brief.md:78-80 | P27 switches from the crate's bench profile |
| N27 | PASS | brief.md:73; at build: brief.md:78-80 | P28 migrations from the crate's bench profile |
| N28 | PASS | at build: brief.md:78-80 | P29-syscalls by kind |
| N29 | PASS | at build: brief.md:78-80 | P30-io-bytes |
| N30 | PASS | profiling.md:258 | (n): kept-store size is the cache's |
| N31 | PASS | api.txt:30-32, brief.md:72 | FAIL before: `worker_cpu` lost its feed; fixed (A2, G2) |
| N32 | PASS | profiling.md:260 | (n): counts no node runs |
| N33 | PASS | api.txt:48-59, brief.md:66 | every counts row carries `rows_in`, `rows_out` by the kit's `leave` |
| N34 | PASS | brief.md:67 | FAIL before: no outcome; `ran`, `no_workers`, `unavailable` at run, on_owner, spread added (fixed) |
| N35 | PASS | brief.md:73 | each bench at N and 4N with the three growth measures |
| N36 | PASS | brief.md:73, moves.tsv:48, tests.tsv:26 | FAIL before: "64 jobs on each adapter; thread_cpu read" left `spread`, `workers_to_start`, `on_owner` unbenched; added (fixed) |
| N37 | PASS | profiling.md:265 | (n): compiles no rules |
| N38 | PASS | at build: brief.md:78-80 | P39-binary-bytes (build profile) |
| N39 | PASS | at build: brief.md:78-80 | P40-compile-s (build profile) |
| N40 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | `enter`/`leave` drive the clock slot at every point |
| N41 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | `enter`/`leave` drive the allocations slot at every point |
| N42 | PASS | tests.tsv:40, :39 | `<crate>_enters_every_point` over `RecordingKit`; profiling.py static clean |
| N43 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | `enter`/`leave` drive the trace slot at every point |
| N44 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | `enter`/`leave` drive the instructions slot at every point |
| N45 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | `enter`/`leave` drive the samples slot at every point |
| N46 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | `enter`/`leave` drive the heap slot at every point |
| N47 | PASS | api.txt:48-59, brief.md:66; at build: brief.md:78-80 | `enter`/`leave` drive the hardware slot at every point |
| N48 | PASS | api.txt:30, :142-149, brief.md:19, :31, :72 | FAIL before: `spread` dropped `child_cpu` and brief.md:19 still said "a private thread_cpu"; now read through RunCounters, `GateKit` composed (fixed) |
| N49 | PASS | api.txt:111, :114, :116-118 | both use-case `new`s and the three adapter factories take `I`, generic |
| N50 | PASS | api.txt:48-59 | point enum in `types` with `From<..> for PointName`; profiling.py static clean |
| N51 | PASS | brief.md:68-70, sheet.md:513-515 | no point in a per-cell, per-row, per-element or per-token loop; each such place named |
| N52 | PASS | brief.md:71, profiling-beads/16-scheduler.md:24 | swappable parts as the locked spec |
| N53 | PASS | brief.md:19, :31, :76-77, sheet.md:302-322 | FAIL before: brief.md:19 and the Files list put a private `thread_cpu` clock in `spread`; `cpu-time` is now named only by the `ThreadCpuClock` adapter (fixed) |
| N54 | PASS | api.txt:149, brief.md:65 | `GateKit` (every slot Off but RunCounters) |
| N55 | PASS | brief.md:74-75 | `scheduler.job` (per step) with the gate line |
| N56 | PASS | brief.md:64-80 | PROFILE item with every label and DONE WHEN results; profiling.py static, check-workorders clean |
| N57 | PASS | sheet.md:386, brief.md:31, :61 | IMPORTS and MAY IMPORT name measure |
| N58 | PASS | api.txt:28-150 | no withdrawn profiling item on the listing; profiling.py static clean |
| N59 | PASS | at build: brief.md:78-80 | `profiling.py outputs --crate ryo_scheduler` prints no MISSING line |

## Fixes made (tagged `[changed: RECHECK 29 Nov: <line id>: ..]` in the files)

- A2, G2, N31, N48: api.txt:30: `SpreadUseCase::spread` answers `Result<Spread<T>, SchedulerError>` again (build 139's `(Vec<T>, f64)`, M33); `child_cpu` is read through `self.instruments.run_counters().thread_cpu()` (O8), so `Spread`/`ChildCpu` (api.txt:31-36) are reached and lint's `worker_cpu` / `admission` keep their source. api.txt:152 records the withdrawn PROFILING form. Move, don't redesign: the locked spec dropped `child_cpu` before O8 was decided; O8 keeps build 139's printed clocks through the kit.
- N48, N53: brief.md:19 `spread`'s clock read through RunCounters, never a private `thread_cpu`; sheet.md Files list and the Directions paragraph the same; `cpu-time` named only by `ThreadCpuClock`.
- D2: sheet.md Files list names the run_clock files (moves.tsv:60), `GateKit`, `SchedulerPoint`, tests/points.rs.
- G1, N36: moves.tsv:48 the core bench rewritten (was path-only) with `Kit::all_off()`; brief.md:24, :73 and tests.tsv:26 add benches for `spread`, `workers_to_start`, `on_owner`.
- N34: brief.md:67 OUTCOMES (`ran`, `no_workers`, `unavailable`).
- N42, N44: tests.tsv:39 `run_enters_one_job_point_per_job_on_its_thread` (the locked spec's Done when); tests.tsv:38 `spread_counts_only..` built over `Kit::all_off().with_run_counters(thread_cpu())`.
- I4: brief.md:50 result without a stale count; :51 `exits 0`; :58-59 both price scripts at `next/build/one-engine/scripts/` (the old malloc path does not exist); :9, :28, :32 recounted (58 moves, 113 public lines: 29, 46, 38; 38 test rows).
- N57: brief.md:63 DO NOT "import a Ryo crate other than measure".
- J3: summary.md FACTORIES with the kit, `thread_cpu()`, `GateKit`, `SchedulerPoint`; enforcement row (measure, `cpu-time` only in the adapter); counts.

## Shared-file changes needed (not edited here)

- tm-entries.md, the `internal-package-allowlist` entry of crates/outbound/idiomatic-sh-ryo-scheduler/Cargo.toml (line 147): `allowed-packages` gains `"idiomatic-sh-ryo-measure"` (now []). `idiomatic-sh-ryo-measure` is in section 1's `internal-packages` (tm-entries.md:12) and the crate depends on it (sheet IMPORTS, brief MAY IMPORT), so the allowlist refuses the manifest as written (E2; the same holds for every engine crate's allowlist)
- profiling-beads/16-scheduler.md (the locked spec): its "Removed profiling code" first two bullets, "Constructors after" `spread` line and "Done when" first bullet (no `Spread`, `ChildCpu`) are superseded by O8 (profiling.md:374, decided after it): mark them `[superseded: O8: `spread` answers `Spread<T>`; `child_cpu` read through RunCounters]` so the spec and api.txt:30 agree; its UNRESOLVED note under "Not checked" is answered by O8
- benchmarks/sheet.md:349-350 (G1): the core `scheduler` and `corpus` benches now build against factories that take the kit: write `rayon(WorkerCount, I)`, `rayon_over(P, I)`, `sequential(I)` and `ignore(root, beside, skipped, I)`, `memory(files, inventory, I)` (each bench passes `ryo_measure::Kit::all_off()`) in the "after" column
- checks/listing-diff.py (A7, every crate): one rule for derived impls. With the DONE WHEN's text input (`cargo public-api -sss`) derived impls are dropped from the built side; with rustdoc JSON (which the line says may stand in) they are kept. So a listing that writes its derives (scheduler) fails the text path and one that omits them (corpus, lint, validate) fails the JSON path. Change: in `built_keys_json`'s `impl()`, skip an impl whose item `attrs` holds `#[automatically_derived]`, and on the listing side skip `impl` lines of a derivable std trait (`Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash`) unless tagged hand-written; or the reverse (keep both) and every listing writes its derives. Either way, one sentence in REVIEW-CHECKLIST.md A7 saying which

## Not checked

- Whether nu-hex 0.4.0 accepts `src/outbound/run_clock/` (an outbound adapter of `ryo_measure::RunCounters`, with no `interface.rs` of its own) under `nu-hex-scheduler`'s `implements = []` was not run through Tastemaker; if it refuses, the entry needs the store's form, `concept-implements = [{ concept = "run_clock", crate = "ryo_measure", interface = "RunCounters" }]` (tm-entries.md, the nu-hex-store line).
- Nothing compiled or run beyond the scripts and the stub type-check.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E2 | PASS | tm-entries.md:149 (allowlist gains `idiomatic-sh-ryo-measure`) |
