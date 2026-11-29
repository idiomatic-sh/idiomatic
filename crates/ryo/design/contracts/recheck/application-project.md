# Recheck 29 Nov: application/project (package idiomatic-sh-ryo-cross_file, library ryo_cross_file)

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Bead ryo-fmx3.1.13.23.4.166.11 (locked spec profiling-beads/11-project.md), epic ryo-fmx3.1.13.23.4. Brief: briefs/RECHECK-29NOV.md.
Scripts run from the contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph,
check-workorders, check-quotes, check-ledger, leaks, dataflow, coverage (0 failures), `profiling.py static application/project`
(nothing printed). Stub workspace (`checks/stub-workspace.py`, 30 crates and the probe) with `RUSTFLAGS='-D warnings' cargo
check` of all 31 packages `--all-targets`: 0 errors, 0 warnings. "build-time" = runs on the built crate; PASS means the brief
carries the command with its expected result. File:line are after the fixes.

**Verdict: FAIL** (E2 and K1 need shared-file changes, and G2/N31's `project=` key needs lint to add the new field; every
line inside the crate's folder passes).

| # | Result | Decides it |
|---|---|---|
| A1 | PASS | api.txt:52 USE CASES, :95 PORTS, :102 FACTORIES, :155 NO LONGER PUBLIC |
| A2 | PASS (fixed) | was FAIL: `CrossFileSpread` (+`spread`), `CrossFileJobs`, `JobAnswers` sat under USE CASES though only `CrossFileUseCaseImpl` calls them, and PORTS said "none"; moved to PORTS (api.txt:96-100). USE CASES: the three use-case traits (:53, :55, :57) and their types |
| A3 | PASS | api.txt:97: the port is declared here and used here |
| A4 | PASS | stub compile 0/0 |
| A5 | PASS | api.txt:155-: `CrossFilePoint` and the withdrawn lines with reasons |
| A6 | PASS | api.txt:103, :111, :114, :152: one `new` per impl; the edges compose them (dataflow_paths.py) |
| A7 | PASS (fixed) | brief.md:73 listing-diff; count corrected (brief.md:39: 63 public lines; api.txt header :12); moves.tsv:76 said crate-internal `Spread { run }`, now the public `CrossFileSpread` |
| B1 | PASS | check-plain 0 |
| B2 | PASS | check-plain 0; the new `workers_cpu` is scheduler's `ChildCpu` newtype |
| B3 | PASS | check-types 0 defined twice (`ChildCpu` reused, not copied) |
| B4 | PASS | stub compile |
| B5 | PASS | api.txt:15-16 |
| C1 | PASS | api.txt:103-116, :149-153: every long-lived collaborator through `new` |
| C2 | PASS | check-di: nothing printed |
| C3 | PASS | `receive` takes the file's hand-over and the scratch shared (api.txt:56) |
| C4 | PASS | `CrossFileEnv` form B (api.txt:107-110, :150-151); the population impl is form A with three |
| C5 | PASS | `Arc<dyn LanguagePort>`, `Arc<dyn SchedulerPort>`, crossed once per project or job batch |
| C6 | PASS | no concrete type named here |
| C7 | PASS (fixed) | tests.tsv:83-84 (execute's port contracts against this crate's impls), :78 contract; :95 `cross_file_calls_the_injected_spread_once_per_call` added |
| D1 | PASS | tm-entries.md:105-106 `crate-cross_file`, `nu-hex-cross_file` |
| D2 | PASS | check-files: nothing printed |
| D3 | PASS | sheet.md 5t: seven concepts, one trait each |
| D4 | PASS | brief.md:5, :86: each file within 400 lines |
| D5 | PASS | check-graph 0; sheet.md:733 IMPORTS = brief.md:41 MAY IMPORT + measure (:105) |
| E1 | PASS | tm-violations.md V2, V16, V32, V43, V78 FIXED |
| E2 | FAIL (shared) | tm-entries.md:105-106 exist; :107 cross_file's internal-package-allowlist lacks `idiomatic-sh-ryo-measure`; brief.md:79 `tm check` cannot exit 0 |
| E3 | PASS | tm-entries.md:551-553 list the project-to-cross_file renames |
| E4 | PASS (fixed) | brief.md:66-71 now names the 10b rules |
| F1 | PASS | sheet.md section 7, brief.md:52 |
| F2 | PASS | packed blocks only (api.txt:37 MOVE note); tests.tsv:76-77 |
| F3 | PASS | tests.tsv:76, :77, :79, :80 |
| F4 | PASS | brief.md:52-64: cells, bar-cell rule, G1, "none of its own" with K assigned elsewhere |
| G1 | PASS | sheet.md section 8: the images and the Tastemaker check reach it through the SDK |
| G2 | PASS (fixed in this crate) | was FAIL: `project=` is build 139's `c.project + c.project_workers_cpu` (sdk entry.rs:363) and `worker_cpu` counts the workers' part (entry.rs:315), but nothing returned the cross-file jobs' CPU; `CrossFileAnswers.workers_cpu` added (api.txt:90; batch.rs:775, closed_workers.rs:312 verified at 2a207464c). Lint must add it (shared change 3) |
| H1 | PASS | api.txt:7 |
| H2 | PASS | L10, L11 behind `CrossFileSpread`; L33, L13 the store's, L35 inside |
| I1 | PASS | check-workorders: nothing printed |
| I2 | PASS | coverage.py 0 failures |
| I3 | PASS (fixed) | old tests restated or carried (tests.tsv:3-92); contract cases for the port now :94 |
| I4 | PASS (fixed) | was FAIL: brief.md:82-83 used `$EVIDENCE` (set nowhere) and `gate<rev>r1`; now absolute paths and the five-workload loop; brief.md:76's test list printed MISSING for `cross_file_contract` (a `fixtures/contract.rs` row), now filtered to test files |
| I5 | PASS | stub compile 0/0 |
| J1 | PASS | check-quotes 0 |
| J2 | PASS | check-ledger 0 |
| J3 | PASS (fixed) | summary.md showed PORTS "none", the three-argument `new` with the scheduler, 11 crates; corrected and tagged |
| K1 | FAIL (shared) | dataflow.dot has the nodes and `implements`/`calls` edges, but no edge `builds` `SpreadService::new`: checks/dataflow_paths.py `_LINT_PARTS` omits it though the probe composes it |
| K2 | PASS | dataflow.py 0 failures |
| K3 | PASS | probe `cargo check -D warnings` 0/0 |
| L1 | PASS | leaks.py 0 |
| L2 | PASS | leaks.py 0 |
| L3 | PASS | leaks.py 0 |
| L4 | PASS | leaks.py 0 |
| M1 | PASS | the project relations come from the language contract and the catalog (`Description::needs_notes`, api.txt:136) |
| M2 | PASS | a project relation may come from any language source (`ProjectInputs`), nothing assumes a parser |
| M3 | PASS | the crate is the repository-wide phase: `cross_file` over every request (api.txt:59) |
| M4 | PASS | `project_population` runs before the first file (api.txt:53) |
| M5 | PASS | unread files are reported per request (`RequestUnread`, api.txt:91) |
| N1 | PASS | build-time: brief.md:55-56, :107-110 |
| N2 | PASS | build-time |
| N3 | PASS (fixed) | brief.md:98 OWNS `project`: the jobs' CPU through RunCounters (O8) returned in `workers_cpu`; brief.md:65, sheet.md section 8 |
| N4 | PASS | n (P4) |
| N5 | PASS | n (P5 `n` for proj) |
| N6 | PASS | build-time: brief.md:110 |
| N7 | PASS | build-time: brief.md:110 |
| N8 | PASS | build-time: brief.md:110 |
| N9 | PASS | build-time: brief.md:110 |
| N10 | PASS | n: the scheduler runs the workers (P11 `n` for proj) |
| N11 | PASS | n (P12 `n` for proj) |
| N12 | PASS (fixed) | brief.md:83 `PRICE_BY_CRATE=1` loop with absolute path |
| N13 | PASS | build-time: brief.md:110 |
| N14 | PASS | build-time: brief.md:110 |
| N15 | PASS | build-time: brief.md:110 |
| N16 | PASS | build-time: brief.md:110 |
| N17 | PASS | build-time: brief.md:110 |
| N18 | PASS | build-time: brief.md:60-61 G2; :110 |
| N19 | PASS | build-time: brief.md:110 |
| N20 | PASS | build-time: brief.md:61 G3; :110 |
| N21 | PASS | build-time: brief.md:110 |
| N22 | PASS | tests.tsv:76, :80 equal allocations at two sizes |
| N23 | PASS | tests.tsv:77 |
| N24 | PASS | n: keeps no answers past the run (P25 `n`) |
| N25 | PASS | build-time: brief.md:108-110 |
| N26 | PASS | build-time |
| N27 | PASS | build-time |
| N28 | PASS | build-time; no disk (brief.md:80 greps `std::fs`) |
| N29 | PASS | build-time; as N28 |
| N30 | PASS | n: keeps no records |
| N31 | PASS (fixed in this crate) | `project=` (G2 above); `visit_projects` is counted by execute's scan per `ProjectTables::file_tables` read (brief.md:98; execute's `ScanCounters.visit_projects`) |
| N32 | PASS | n (P33 `n` for proj) |
| N33 | PASS | build-time; rows in and out per point in the locked spec (11-project.md:14-40) |
| N34 | PASS | each answer is its own point: `cross_file.evaluate.memo_hit`/`memo_miss`, `cross_file.repeats.prior` (1 on a hit, 0 on a miss) (brief.md:91) |
| N35 | PASS | profiling.py static; brief.md:99 |
| N36 | PASS (fixed) | brief.md:99 names every public method, `spread/spread` among them (was "one per use-case method") |
| N37 | PASS | n |
| N38 | PASS | build-time |
| N39 | PASS | build-time |
| N40 | PASS | build-time |
| N41 | PASS | build-time |
| N42 | PASS | tests.tsv:93 `project_enters_every_point` |
| N43 | PASS | build-time |
| N44 | PASS | build-time |
| N45 | PASS | build-time |
| N46 | PASS | build-time |
| N47 | PASS | build-time |
| N48 | PASS (fixed) | moves.tsv:17, :20: build 139's `thread_cpu()` around the cross-file run (batch.rs:675, :758, :776) dropped (the edge times `cross_file`), the jobs' CPU read through RunCounters |
| N49 | PASS (fixed) | api.txt:103, :111, :114, :152 take the kit; was FAIL: api.txt:103 built the crate-private services "from clones of the kit" against PATTERN.md section 9 rule 1; now they take none (sheet.md last paragraph, brief.md DO NOT) |
| N50 | PASS | api.txt:157 `CrossFilePoint`, :183 `From<CrossFilePoint> for PointName` |
| N51 | PASS | brief.md:92-96 |
| N52 | PASS (fixed) | brief.md:97 = profiling-beads/11-project.md:39, named `CrossFileSpread` as on the listing |
| N53 | PASS (fixed) | was FAIL: moves rows carried build 139's ledger calls and clocks with no fate; moves.tsv:17-20, :35 now turn each ledger site into its point, drop `flush` and the local clocks (verified at 2a207464c) |
| N54 | PASS | build-time: brief.md:83, G4 :61 |
| N55 | PASS | brief.md:100-104 |
| N56 | PASS | brief.md:89-110 |
| N57 | PASS | sheet.md:733, brief.md:41, :105 |
| N58 | PASS (fixed) | api.txt:191's reason cited the edge's `Timed<T>`, now the kit's points |
| N59 | PASS | build-time: brief.md:110 |

## Fixes made (all tagged `[changed: RECHECK 29 Nov: <id>: ..]` or `[new: RECHECK 29 Nov: ..]`)

- api.txt: `CrossFileSpread` block to PORTS (A2); `CrossFileAnswers.workers_cpu` (G2, N3, N31); `CrossFileUseCaseImpl::new` no
  longer hands the kit to private services (N49); `CrossFileEnv::Profile`'s reason without `Timed<T>` (N58); count note (A7).
- brief.md: count (A7), tests (I3), the 10b rules and the stale `SchedulerPort` note (E4, J3), OWNS and the `project=` line (N3,
  N31), absolute script paths and the price loop (I4, N12), the test-list filter (I4), the benches by name (N36), the trait's
  listed name (N52), a DO NOT item (N49).
- moves.tsv rows 17-20, 35 (ledger sites become points, clocks dropped or through RunCounters: N48, N53), 76 (`pub trait`: A7).
- tests.tsv: the `CrossFileSpread` contract row (I3) and the swapped-spread row (C7).
- sheet.md: section 8's `project=` row (G2); closing paragraph on points, the kit and `workers_cpu` (N49, A2).
- summary.md: PORTS, FACTORIES, `workers_cpu`, 12 crates (J3).

## Shared-file changes needed (not edited)

1. tm-entries.md:107: add `"idiomatic-sh-ryo-measure"` to cross_file's `allowed-packages` (E2).
2. checks/dataflow_paths.py `_LINT_PARTS`: add `"ryo_cross_file::domain::spread::service::SpreadService::new"` (K1).
3. inbound/lint (another crate's folder): `print_measurement`'s `project=` must be lint's timing of `cross_file` plus
   `CrossFileAnswers.workers_cpu`, and `worker_cpu`/`admission` must count `workers_cpu` (build 139's sdk entry.rs:315, :363);
   lint sheet.md:620's "executor-internal fields are not reachable" is no longer true (execute's `ScanCounters` and
   `ScanScratch::open_counters` now carry them).
4. profiling-beads/11-project.md:58-60 ("built by the owning use case's `new` from a clone of the kit") contradicts PATTERN.md
   section 9 rule 1; change to "take no kit".


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E2 | PASS | tm-entries.md:109 (allowlist gains `idiomatic-sh-ryo-measure`) |
| K1 | PASS | checks/dataflow_paths.py:26 (`_LINT_PARTS`); dataflow.dot:91 (3 `builds` edges, from `ryo_cli::resources::run`, `ryo::linter::Linter::new`, `ryo::query::run`) |
| G2 | PASS | inbound/lint/api.txt:227, sheet.md:453, :620, brief.md:61 (`print_measurement` prints every build-139 key from execute's `ScanCounters`/`open_counters`; `project=` and `worker_cpu` with `CrossFileAnswers.workers_cpu`); tests.tsv:213 `print_measurement_prints_every_check_session_key` |
| N31 | PASS | inbound/lint/api.txt:227, sheet.md:453, :620, brief.md:61 (`print_measurement` prints every build-139 key from execute's `ScanCounters`/`open_counters`; `project=` and `worker_cpu` with `CrossFileAnswers.workers_cpu`); tests.tsv:213 `print_measurement_prints_every_check_session_key` |
