# Recheck 29 Nov: application/execute

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Bead ryo-fmx3.1.13.23.4.166.10 (locked spec profiling-beads/10-execute.md), epic ryo-fmx3.1.13.23.4. Brief: briefs/RECHECK-29NOV.md.
Scripts run from the contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph,
check-workorders, check-quotes, check-ledger, leaks, dataflow, coverage (0 failures), `profiling.py static application/execute`
(nothing printed). Stub workspace (`checks/stub-workspace.py`, 30 crates and the probe) with `RUSTFLAGS='-D warnings' cargo
check` of all 31 packages `--all-targets`: 0 errors, 0 warnings. "build-time" = runs on the built crate; PASS means the brief
carries the command with its expected result. File:line are after the fixes.

**Verdict: FAIL** (E2 and K1 need shared-file changes, and N31's keys need lint to print the new carriers; every line inside the crate's folder passes).

| # | Result | Decides it |
|---|---|---|
| A1 | PASS | api.txt:57 USE CASES, :114 PORTS, :133 FACTORIES, :182 NO LONGER PUBLIC |
| A2 | PASS (fixed) | was FAIL: `ScreeningPass` (+`pass`) and `ScreenedFile` sat under USE CASES though only `ScanUseCaseImpl` calls them; moved to PORTS (api.txt:116-118). USE CASES: `ScanUseCase::scan` (:58-59) with its handle `ScanWorkers` (:60-64) and the types they reach |
| A3 | PASS | api.txt:116-131: `ScreeningPass`, `ProjectTables`, `CrossFileSink`, `HostTables` declared here, used here |
| A4 | PASS | stub compile 0/0; the ports' signatures name only listed types |
| A5 | PASS | api.txt:182-: `ExecutePoint` and the withdrawn items, each with its reason |
| A6 | PASS | api.txt:144, :179: one `new` per impl; only edges compose them (dataflow_paths.py:378-380) |
| A7 | PASS (fixed) | brief.md:75 listing-diff; count corrected (brief.md:32: 87 public lines); moves.tsv:7 said `pub(crate) trait ScreeningPass`, now `pub` |
| B1 | PASS | check-plain 0 |
| B2 | PASS | check-plain 0 (`ThreadSeconds(pub f64)`, `RuleCount(pub u64)` are named newtypes) |
| B3 | PASS | check-types 0 defined twice |
| B4 | PASS | stub compile |
| B5 | PASS | api.txt:13-14; no layout word in a signature |
| C1 | PASS | api.txt:138-144, :176-177: every long-lived collaborator through `ScanEnv` and `new` |
| C2 | PASS | check-di: nothing printed; `ScanScratch::store`/`parts` gone (api.txt:213-216) |
| C3 | PASS | api.txt:121, :129: dictionary and writers lent within one call (PATTERN.md section 7) |
| C4 | PASS (fixed) | form B, one `ScanEnv` (api.txt:138); its tag now names the seven collaborators (was a list with `Profile`) |
| C5 | PASS | `dyn` only on `TableFill`, `FileProject`, `ProjectTables`, `HostTables`, crossed once per call or file (api.txt:65, :74) |
| C6 | PASS | no concrete type named; compositions are the edges' |
| C7 | PASS (fixed) | tests.tsv:156-158 contract cases through fakes; :177 `scan_calls_the_injected_screening_pass_once_per_file` added (the locked spec's swapped-pass test had no row) |
| D1 | PASS | tm-entries.md:97-98 `crate-execute`, `nu-hex-execute` |
| D2 | PASS | check-files: nothing printed |
| D3 | PASS | sheet.md 5u, 5t: one trait per concept, service.rs implements it |
| D4 | PASS | brief.md:2 pick 2: oversized moved files split into five concepts |
| D5 | PASS | check-graph 0; sheet.md:816 IMPORTS = brief.md:34 MAY IMPORT + measure (:105) |
| E1 | PASS | tm-violations.md V1, V15, V31, V56, V57, V77 FIXED; V42 DECISION settled by PATTERN.md section 7 ("execute's and lint's decision 7 are settled by this rule") |
| E2 | FAIL (shared) | tm-entries.md:97-98 exist, but :99 execute's internal-package-allowlist lacks `idiomatic-sh-ryo-measure`; brief.md:82 `tm check` cannot exit 0 |
| E3 | PASS | tm-entries.md:239 (`fact-reads-through-lookup`) names the new path |
| E4 | PASS (fixed) | brief.md:69-73 now names the 10b rules besides 5c, 5d, 6a |
| F1 | PASS | sheet.md section 7: each live row names its keeper |
| F2 | PASS | tests.tsv:150-152; sheet.md 6n |
| F3 | PASS | tests.tsv:150 allocations, :151 crossings, :152 lent relations |
| F4 | PASS | brief.md:51-67: gate cells, bar-cell rule, G1 +0.2%, gate-outcome.md:443 and :446 items with their figures |
| G1 | PASS | the lint images reach it through the SDK; bench added (brief.md:100) |
| G2 | PASS (fixed in this crate) | brief.md:67 `ryo::node_counters`; the `CHECK_SESSION live` keys the scan feeds now all have a carrier (N31) |
| H1 | PASS | api.txt:8 one thing |
| H2 | PASS | levers L19, L21, L44 inside the crate or behind `ScreeningPass`; L20, L7 are later iterations not carried here |
| I1 | PASS | check-workorders: nothing printed |
| I2 | PASS | coverage.py 0 failures |
| I3 | PASS (fixed) | old tests carried or restated (tests.tsv:3-173); contract cases for every port, now with :176 for `ScreeningPass` |
| I4 | PASS (fixed) | brief.md:75-85, :108-112 commands with results; the new grep (:84) and heap line (:112) are commands with results; tests count corrected (175) |
| I5 | PASS | stub compile 0/0 |
| J1 | PASS | check-quotes 0 |
| J2 | PASS | check-ledger 0 |
| J3 | PASS (fixed) | summary.md showed `unclaimed: &Screens`, `ScanLanguage.screens`, the four-collaborator `ScanEnv`, an `open` without `Shared`, 10 crates, decision 14 "open", and no `ScreeningPass`; corrected and tagged |
| K1 | FAIL (shared) | dataflow.dot has the use case, ports and impls, but no edge `builds` `ScreeningPassService::new`: checks/dataflow_paths.py `_LINT_PARTS` omits it though the probe composes it (:378) |
| K2 | PASS | dataflow.py 0 failures |
| K3 | PASS | probe `cargo check -D warnings` 0/0 |
| L1 | PASS | leaks.py 0 |
| L2 | PASS | leaks.py 0 |
| L3 | PASS | leaks.py 0 |
| L4 | PASS | leaks.py 0, check-graph 0 |
| M1 | PASS | relations reach the scan through the catalog and `BoundPrograms::reads`; no relation named in the contract |
| M2 | PASS | inputs filled on first use from whatever source `Programs::input` names (host, project, language) |
| M3 | PASS | `CrossFileSink` and `ProjectTables` carry repository-wide answers (api.txt:120-126) |
| M4 | PASS | `ScanWorkers::share` (api.txt:63) is the seam for a whole-program part before the per-file one |
| M5 | PASS | partial reads travel with every answer (`PartialRead`, api.txt:81-83, :130) |
| N1 | PASS | build-time: brief.md:54-55, :108-111 |
| N2 | PASS | build-time: as N1 |
| N3 | PASS | brief.md:99 OWNS `read_parse`, `first`, `second` (`ScanClocks`, through RunCounters, O8); api.txt:95 |
| N4 | PASS | n: no start-up (P4 `n`) |
| N5 | PASS | n: no warm or edit figure (P5 `n`) |
| N6 | PASS | build-time: brief.md:111 |
| N7 | PASS | build-time: brief.md:111 |
| N8 | PASS | build-time: brief.md:111 |
| N9 | PASS | build-time: brief.md:111 |
| N10 | PASS | n: runs no workers of its own (P11 `n`) |
| N11 | PASS | build-time: brief.md:111 |
| N12 | PASS | brief.md:85 `PRICE_BY_CRATE=1` for the five workloads |
| N13 | PASS | build-time: brief.md:111 |
| N14 | PASS | build-time: brief.md:111 |
| N15 | PASS | build-time: brief.md:111 |
| N16 | PASS | build-time: brief.md:111 |
| N17 | PASS | build-time: brief.md:111 |
| N18 | PASS | build-time: brief.md:57-58 G2; :110 |
| N19 | PASS | build-time: brief.md:111 |
| N20 | PASS | build-time: brief.md:58 G3; :110 |
| N21 | PASS | build-time: brief.md:111 |
| N22 | PASS | tests.tsv:150 allocations of `scan` equal at two sizes of N (1,000 and 100,000) |
| N23 | PASS | tests.tsv:151 |
| N24 | PASS (fixed) | was FAIL: row 18's bar (58,324,039 retained bytes) sat in PERF TO HOLD (brief.md:59) but no DONE WHEN line; brief.md:112 added |
| N25 | PASS | build-time: brief.md:109-111 |
| N26 | PASS | build-time: brief.md:109-111 |
| N27 | PASS | build-time: brief.md:109-111 |
| N28 | PASS | build-time: brief.md:111; no I/O (brief.md:83 greps `std::fs`) |
| N29 | PASS | build-time: as N28 |
| N30 | PASS | n: keeps no records (P31 `n`) |
| N31 | PASS (fixed in this crate) | was FAIL: build 139's visit fed `distinct_pairs`, `literal_positions`, `visit_projects`, `bound_proofs`, `requirement_bindings`, `requirement_programs` into `CHECK_SESSION live` (check_session.rs:958, :965, :1291, :1310-1314, :1405, verified), but `ScanCounters` carried none of them (lint sheet.md:620: "not reachable"); `ScanCounters` gains three counts, `ScanClocks.bound_proofs`, `ScanScratch::open_counters` and `OpenCounters` (api.txt), brief.md item 5 lists the keys; lint must print them (shared change 4) |
| N32 | PASS | brief.md:67 |
| N33 | PASS | build-time: brief.md:111; rows in and out per point in the locked spec (10-execute.md:10-34) |
| N34 | PASS (fixed) | was FAIL: no answer was counted at a point; brief.md:97 OUTCOMES at `execute.rule.evaluate` (`productive`, `empty`, `refused`) |
| N35 | PASS | profiling.py static; brief.md:100 |
| N36 | PASS (fixed) | brief.md:100 now covers `ScanWorkers::share` beside `open`, `scan`, `pass` |
| N37 | PASS | n: compiles no rules |
| N38 | PASS | build-time: brief.md:111 |
| N39 | PASS | build-time: brief.md:111 |
| N40 | PASS | build-time: brief.md:111 |
| N41 | PASS | build-time: brief.md:111 |
| N42 | PASS | tests.tsv:175 `execute_enters_every_point` |
| N43 | PASS | build-time: brief.md:111 |
| N44 | PASS | build-time: brief.md:111 |
| N45 | PASS | build-time: brief.md:111 |
| N46 | PASS | build-time: brief.md:111 |
| N47 | PASS | build-time: brief.md:111 |
| N48 | PASS (fixed) | moves.tsv:8, :112 read the clock through the kit's RunCounters slot (O8); api.txt:95 and sheet.md 5s (was "filled only under `bench-hooks`") tagged |
| N49 | PASS (fixed) | api.txt:144, :176, :179 take the kit; was FAIL: api.txt:144 built the crate-private services "from clones of the kit" against PATTERN.md section 9 rule 1; now they take none (sheet.md last paragraph, brief.md DO NOT) |
| N50 | PASS | api.txt:184 `ExecutePoint` (types.rs), :206 `From<ExecutePoint> for PointName` |
| N51 | PASS | brief.md:93-96 |
| N52 | PASS | brief.md:98 = profiling-beads/10-execute.md:16 (`ScreeningPass`), injected (api.txt:177) |
| N53 | PASS (fixed) | was FAIL: moves rows carried build 139's ledger calls and `thread_cpu()` sites with no fate; moves.tsv:16-19 (clocks through RunCounters, ledger scope :1561 becomes `execute.rule.evaluate`), :20 (`VEC_STEP_TIME` print dropped), :43 (`carried-<i>` rows become `execute.carry.gather`), all verified at 2a207464c; brief.md:84 greps for local clocks and the ledger |
| N54 | PASS | build-time: brief.md:85, :58 G4 |
| N55 | PASS | brief.md:101-105; profiling.py static |
| N56 | PASS | brief.md:90-112 |
| N57 | PASS | sheet.md:816, brief.md:34, :106 |
| N58 | PASS (fixed) | profiling.py static; api.txt:209's reason cited the edge's `Timed<T>` (the withdrawn design), now the kit's points |
| N59 | PASS | build-time: brief.md:111 |

## Fixes made (all tagged `[changed: RECHECK 29 Nov: <id>: ..]` or `[new: RECHECK 29 Nov: ..]`)

- api.txt: `ScanCounters.{distinct_pairs, literal_positions, visit_projects}`, `ScanClocks.bound_proofs`, `ScanScratch::open_counters`, `OpenCounters` (N31, G2); `ScreeningPass` block to PORTS (A2); `ScanUseCaseImpl::new` no longer hands the kit to private services (N49);
  `ScanEnv` tag lists its seven collaborators (C4, J3); screen decision 7 noted decided (J3); `ScanClocks` read through
  RunCounters (N48); `ScanEnv::Profile`'s reason without `Timed<T>` (N58).
- brief.md: public-line count (A7), tests count (I3), the 10b rules (E4), OUTCOMES (N34), `scan_workers/share` bench (N36), the
  local-clock grep (N53), the retained-bytes DONE WHEN line (N24), a DO NOT item (N49).
- moves.tsv rows 7 (`pub trait`, A7), 16-19 and 43 (each clock read through RunCounters, each ledger site its point: N48, N53) and 20 (`VEC_STEP_TIME` dropped, N53).
- tests.tsv: the `ScreeningPass` contract row (I3) and the swapped-pass row (C7).
- sheet.md: 5s phase clocks (N48); closing paragraph on which holder enters which point (N49, A2).
- summary.md: the listing's current shape (J3).

## Shared-file changes needed (not edited)

1. tm-entries.md:99: add `"idiomatic-sh-ryo-measure"` to execute's `allowed-packages` (E2).
2. checks/dataflow_paths.py `_LINT_PARTS`: add `"ryo_execute::domain::screening_pass::service::ScreeningPassService::new"` (K1).
3. inbound/lint (another crate's folder): `print_measurement` prints `distinct_pairs`, `literal_positions`, `visit_projects`, `certified_pairs` (`certified`), `bound_proofs` from the summed `ScanCounters`, and `requirement_bindings`, `requirement_programs` from each worker's `ScanScratch::open_counters` before `close`, as build 139's sdk measure.rs:18-30; lint sheet.md:620's "not reachable" is withdrawn.
4. profiling-beads/10-execute.md:46-48 and :38 ("built by `ScanUseCaseImpl::new` from a clone of `E::Instruments`") contradict
   PATTERN.md section 9 rule 1; change to "take no kit". Its :131 UNRESOLVED (dropping `ScanClocks`) is settled by O8 and can
   say so.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E2 | PASS | tm-entries.md:101 (allowlist gains `idiomatic-sh-ryo-measure`) |
| K1 | PASS | checks/dataflow_paths.py:25 (`_LINT_PARTS`); dataflow.dot:78 (3 `builds` edges, from `ryo_cli::resources::run`, `ryo::linter::Linter::new`, `ryo::query::run`) |
| N31 | PASS | inbound/lint/api.txt:227, sheet.md:453, :620, brief.md:61 (`print_measurement` prints every build-139 key from execute's `ScanCounters`/`open_counters`; `project=` and `worker_cpu` with `CrossFileAnswers.workers_cpu`); tests.tsv:213 `print_measurement_prints_every_check_session_key` |
