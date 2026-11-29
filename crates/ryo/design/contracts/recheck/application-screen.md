# Recheck 29 Nov: application/screen

Bead ryo-fmx3.1.13.23.4.166.9 (locked spec profiling-beads/9-screen.md), epic ryo-fmx3.1.13.23.4. Brief: briefs/RECHECK-29NOV.md.
Scripts run from the contracts folder after the fixes: check-plain, check-types, check-di, check-files, check-graph,
check-workorders, check-quotes, check-ledger, leaks, dataflow, coverage (0 failures), `profiling.py static application/screen`
(nothing printed). Stub workspace regenerated (`STUB_LOCK=<2a207464c Cargo.lock> python3 checks/stub-workspace.py`, 30 crates
plus the probe) and `RUSTFLAGS='-D warnings' cargo check` of all 31 packages `--all-targets`: 0 errors, 0 warnings, before
and after the fixes. "build-time" = a check that runs on the built crate; PASS means the brief carries the command with its
expected result. File:line are after the fixes.

**Verdict: FAIL** (E2 and K1 need shared-file changes, and N31's keys need lint to print the new carriers; every line inside the crate's folder passes).

| # | Result | Decides it |
|---|---|---|
| A1 | PASS | api.txt:46 USE CASES, :96 PORTS, :140 FACTORIES, :175 NO LONGER PUBLIC |
| A2 | PASS (fixed) | was FAIL: `Price`, `Clauses`, `WitnessRun`, `WitnessProgram` sat under USE CASES though only the crate's own impls call them; moved to PORTS (api.txt:97-104). USE CASES: the two use-case traits (:47, :49) and the types their signatures reach, with `ScreenScratch`'s and `Screens`' readers (:60-61, :81-94) |
| A3 | PASS | api.txt:97-106: every port declared here, used here (the three parts by the use-case impls; `ScreenFile` by `screen`) |
| A4 | PASS (fixed) | was FAIL: execute publishes an `Answered` verdict's nodes and hands `Absent` inputs up empty (execute sheet.md:353, :573; execute moves.tsv:42 `publish_locations`), but `ScreenScratch::{absent, located}`, `LocatedNodes`, `NodeSet` (`iter`, `occupancy`), `Occupancy`, `LocationColumn` were private; public again, api.txt:81-94. Stub compile 0/0 |
| A5 | PASS (fixed) | NO LONGER PUBLIC api.txt:175-: each with its reason; the 13 wrongly private lines (reason "no caller outside the crate needs it" was false) moved out |
| A6 | PASS | api.txt:141-173: one `new` per impl/service; only the edges compose them (checks/dataflow_paths.py:308-309, :378-380) |
| A7 | PASS (fixed) | brief.md:36 DONE WHEN listing-diff (brief.md:69); count corrected (104 public lines); moves.tsv:102, :108, :109 said `pub(crate) trait`, now `pub trait` as listed |
| B1 | PASS | check-plain: 0 |
| B2 | PASS | check-plain: 0 |
| B3 | PASS | check-types: 909 types, 0 defined twice |
| B4 | PASS | stub compile 0 errors 0 warnings |
| B5 | PASS | api.txt header :10-11; no mask, row, column or slot word in a signature |
| C1 | PASS (fixed) | api.txt:142, :145 the parts and the kit through `new`; sheet.md 5t "hold nothing .. new()" tagged |
| C2 | PASS | check-di: nothing printed; no store in any method (api.txt:48, :50) |
| C3 | PASS | api.txt:48 `&mut impl Intern` lent within one call (PATTERN.md section 7, pick 1); `screen` takes only the file, scratch, verdicts (:50) |
| C4 | PASS | api.txt:141 `PrepareScreensUseCaseImpl<P, I>` (2), :144 `ScreenUseCaseImpl<C, W, I>` (3): form A, generic |
| C5 | PASS | no `dyn` on the listing; `F: ScreenFile` generic (api.txt:50) |
| C6 | PASS | no concrete implementation named outside the factories; edges compose (dataflow_paths.py:308-309) |
| C7 | PASS | tests.tsv:12, :15-17, :26 drive the crate through a counting fixture `ScreenFile`; tests.tsv:25 contract cases |
| D1 | PASS | tm-entries.md:90 `nu-hex-screen` (nu-hex), :89 `crate-screen` |
| D2 | PASS | check-files: nothing printed |
| D3 | PASS | sheet.md 5x, 5t: one trait per concept in interface.rs, service.rs implements it |
| D4 | PASS | sheet.md 5x: each file within 400 lines; no catch-all name |
| D5 | PASS | check-graph 0; sheet.md:654 IMPORTS equals brief.md:38 MAY IMPORT + measure (brief.md:101) |
| E1 | PASS | tm-violations.md V3, V17, V33, V52, V58, V79: all FIXED; no open row |
| E2 | FAIL (shared) | tm-entries.md:89-90 exist, but :91 the internal-package-allowlist of screen's Cargo.toml lacks `idiomatic-sh-ryo-measure`, so brief.md:75 `tm check` cannot exit 0 with the Cargo.toml of moves.tsv:3 |
| E3 | PASS | no rule hard-codes an old executor path for this crate (tm-entries.md:89-91 at the new path) |
| E4 | PASS (fixed) | brief.md:64-67 names no-cell-copies, static-domain-interfaces, test-only-features and now the 10b rules; all drafted in tm-entries.md 6a, 5c, 10b |
| F1 | PASS | sheet.md section 7: rows 11, 19, 21, 28, 29, 35, 49 each name the item that keeps it |
| F2 | PASS | api.txt:109 `Reader<'r>: TableRead + Copy`; no owned cell list (sheet.md 5r F2) |
| F3 | PASS | tests.tsv:13, :14, :29 (allocation and crossing tests) |
| F4 | PASS | brief.md:51-62: gate cells, bar-cell rule, G1 +0.2%, "none of its own" (gate-outcome.md:441 names no screen item); stale clause tagged |
| G1 | PASS | sheet.md section 8: the lint images reach it through the SDK and name nothing here; `benches/performance.rs` added (brief.md:96) |
| G2 | PASS | brief.md:63: `CHECK_SESSION` `screen`, `bound_proofs`, `skipped`, `certified` still printed (execute counts them) |
| H1 | PASS | sheet.md:21 one thing |
| H2 | PASS | levers.md:67 L22 ONE-CRATE; L20 and L7 are later iterations this build does not carry (brief.md:57, sheet.md 5r) |
| I1 | PASS | check-workorders: nothing printed |
| I2 | PASS | coverage.py: 0 failures |
| I3 | PASS (fixed) | tests.tsv:3-9 carry the 7 old tests; contract cases: :25 `ScreenFile`, now :30-32 for the three injected parts |
| I4 | PASS (fixed) | brief.md:69-78, :104-106: commands with expected results; the pair-diagnostics build line (was :74) replaced by a `git grep` with "prints nothing"; test count corrected (29) |
| I5 | PASS | stub compile 0 errors 0 warnings |
| J1 | PASS | check-quotes: 0 failures |
| J2 | PASS | check-ledger: 0 failures |
| J3 | PASS (fixed) | summary.md: FACTORIES said "`new()`, nothing handed in", decision 7 "open", the three ports absent, 8 crates, `absent` shown public while private; all corrected and tagged |
| K1 | FAIL (shared) | dataflow.dot holds the screen's nodes, `implements` and `calls` edges, and the edges' `builds` of the two use-case factories, but no edge `builds` `PriceService::new`, `ClausesService::new`, `WitnessRunService::new`: checks/dataflow_paths.py `_LINT_PARTS` omits them though the probe composes them (:378-380, :802-803) |
| K2 | PASS | dataflow.py: 0 failures |
| K3 | PASS | `cargo check -p idiomatic-sh-ryo-probe`, `-D warnings`: 0 errors 0 warnings |
| L1 | PASS | leaks.py 0 |
| L2 | PASS | leaks.py 0 |
| L3 | PASS | leaks.py 0; sheet.md 5L: tree-read relations are the catalog's answer |
| L4 | PASS | leaks.py 0; check-graph 0 |
| M1 | PASS | relations reach the screen through `ScreenFile::facts(Relation)` and `ScreenLanguage.relations` (api.txt:63, :110): any catalog relation |
| M2 | PASS | `Facts`, `RowsKnown`, `read_in_part` (api.txt:110-114) say nothing of who fills a relation |
| M3 | PASS | `Verdict::Absent` carries cross-file inputs (api.txt:52); nothing assumes per-file only |
| M4 | PASS | the screen is per worker and per file and reads whatever the file lends; a phase before needs no change here |
| M5 | PASS | `Facts::Unknown` and a partial read never give `Skip` (api.txt:121, :113; tests.tsv:15-16) |
| N1 | PASS | build-time: bar-cell rule brief.md:51-52; brief.md:104-106 |
| N2 | PASS | build-time: as N1 |
| N3 | PASS | n: the screen produces none of the seven phase clocks (profiling.md section 3, P3 `n` for scr); execute times it |
| N4 | PASS | n: no start-up (P4 `n`) |
| N5 | PASS | n: no warm or edit figure (P5 `n`) |
| N6 | PASS | build-time: brief.md:106 `profiling.py outputs` |
| N7 | PASS | build-time: brief.md:106 |
| N8 | PASS | build-time: brief.md:106 |
| N9 | PASS | build-time: brief.md:106 |
| N10 | PASS | n: no workers of its own (P11 `n`) |
| N11 | PASS | build-time: brief.md:106 |
| N12 | PASS | brief.md:78 `PRICE_BY_CRATE=1` for fastapi, dagster, hono, ripgrep, root |
| N13 | PASS | build-time: brief.md:106 |
| N14 | PASS | build-time: brief.md:106 |
| N15 | PASS | build-time: brief.md:106 |
| N16 | PASS | build-time: brief.md:106 |
| N17 | PASS | build-time: brief.md:106 |
| N18 | PASS | build-time: brief.md:56 G2; brief.md:106 |
| N19 | PASS | build-time: brief.md:106 |
| N20 | PASS | build-time: brief.md:56 G3 +0.5%; brief.md:106 |
| N21 | PASS | build-time: brief.md:106 |
| N22 | PASS (fixed) | was FAIL: tests.tsv:13 bounds growth with N but names no N and 4N count (P23 `·6` for screen); tests.tsv:29 `screen_allocations_independent_of_n` added |
| N23 | PASS | tests.tsv:14 `screen_crossings_equal_the_cells_read` |
| N24 | PASS | n: keeps no answers past the run (P25 `n`) |
| N25 | PASS | build-time: brief.md:105-106 |
| N26 | PASS | build-time: brief.md:105-106 |
| N27 | PASS | build-time: brief.md:105-106 |
| N28 | PASS | build-time: brief.md:106; no I/O in the crate (application, no outbound port of its own) |
| N29 | PASS | build-time: as N28 |
| N30 | PASS | n: keeps no records (P31 `n`) |
| N31 | PASS (fixed in this crate) | was FAIL: `literal_positions` and `requirement_programs` (build 139's `CHECK_SESSION live` keys, check_session.rs:1310, :961-965, verified) had no carrier out of the screen (lint sheet.md:620: "not reachable"); `ScreenScratch::literal_positions` and `Screens::requirement_programs` added (api.txt USE CASES), read by execute into its counters; lint must print them (shared change 4) |
| N32 | PASS | n: counts no node runs (P33 `n`) |
| N33 | PASS | n: makes no rows; the locked spec's rows in and out are carried at each point (profiling-beads/9-screen.md:10-25) |
| N34 | PASS (fixed) | was FAIL: the screen's answers (P35 `O`) were not accounted for; brief.md:93 says each verdict is per element and is counted as rows in and out of the two pass points and by execute's `skipped`, `certified` |
| N35 | PASS | profiling.py static; brief.md:96 N and 4N, three growth measures |
| N36 | PASS (fixed) | was FAIL (Read): BENCH covered the use cases only; brief.md:96 adds `price/arrange`, `clauses/contents`, `witness_run/checks`; sheet.md section 8 "none is proposed" tagged |
| N37 | PASS | n: compiles no rules (P38 `n`) |
| N38 | PASS | build-time: brief.md:106 |
| N39 | PASS | build-time: brief.md:106 |
| N40 | PASS | build-time: brief.md:106 |
| N41 | PASS | build-time: brief.md:106 |
| N42 | PASS | tests.tsv:28 `screen_enters_every_point`; profiling.py static |
| N43 | PASS | build-time: brief.md:106 |
| N44 | PASS | build-time: brief.md:106 |
| N45 | PASS | build-time: brief.md:106 |
| N46 | PASS | build-time: brief.md:106 |
| N47 | PASS | build-time: brief.md:106 |
| N48 | PASS | the crate reads no run counter itself; `CHECK_SESSION` keys are execute's (brief.md:63) |
| N49 | PASS (fixed) | api.txt:142, :145, :163 and the two other services take `I: Instruments`, generic; was FAIL: api.txt said the use case builds its crate-private services "from clones of the kit", against PATTERN.md section 9 rule 1 ("hands a clone to nothing it builds"); now they take no kit (api.txt:142 tag, sheet.md last paragraph, brief.md DO NOT) |
| N50 | PASS | api.txt:177 `ScreenPoint` (types.rs), :192 `From<ScreenPoint> for PointName`; brief.md:84 |
| N51 | PASS | brief.md:85-93 one line per per-element and per-token place |
| N52 | PASS | brief.md:94 = profiling-beads/9-screen.md:15, :20, :22 (`Price`, `Clauses`, `WitnessRun`), each injected (api.txt:142, :145) |
| N53 | PASS (fixed) | was FAIL: moves.tsv:3 moved the `pair-diagnostics` feature and five env switches, :44 `Meter`, :40 the `phase` clock (`thread_cpu`), :57, :66 `const PROFILE`; brief.md:74 built the feature; sheet.md section 8 kept them. All withdrawn and tagged; brief.md:74 now a `git grep` that prints nothing |
| N54 | PASS | build-time: brief.md:78 G1 with AllOff; G4 brief.md:56 |
| N55 | PASS | brief.md:97-100; profiling.py static |
| N56 | PASS | brief.md:82-106; profiling.py static, check-workorders |
| N57 | PASS | sheet.md:654, brief.md:38, :101 |
| N58 | PASS | profiling.py static; api.txt:158-160 (DATAFLOW) says screen never called `Profile` |
| N59 | PASS | build-time: brief.md:106 |

## Fixes made (all tagged `[changed: RECHECK 29 Nov: <id>: ..]`)

- api.txt: `ScreenScratch::literal_positions`, `Screens::requirement_programs` (N31); the three injected parts and `WitnessProgram` moved from USE CASES to PORTS (A2); `ScreenScratch::{absent, located}`,
  `LocatedNodes`, `NodeSet` with `iter` and `occupancy`, `Occupancy`, `LocationColumn` made public again (A4, A5); the
  `PrepareScreensUseCaseImpl::new` note no longer hands the kit to crate-private services (N49); "Nothing is handed in at
  construction" corrected (A2, J3).
- brief.md: public-line count (A7), tests count and the test-list count (I3, I4), the `pair-diagnostics` build line replaced by a
  `git grep` (N53), the verdicts line under NOT MEASURED AT A POINT (N34), the three injected parts' benches (N36), the profiling
  rules under TASTEMAKER (E4), the stale gate-outcome clause (F4), two DO NOT items (N49, N53).
- moves.tsv rows 3, 33, 40, 44, 57, 66 (the diagnostics dropped, the phase clock becomes points: N53) and 102, 108, 109
  (`pub trait`: A7).
- tests.tsv: `screen_allocations_independent_of_n` (N22) and the three contract-case rows for `Price`, `Clauses`, `WitnessRun` (I3).
- sheet.md: section 8 diagnostics and "no micro-benchmark" (N53, N36), 5x "none is public" and the `Meter` in price (A2, N53),
  5t "hold nothing" (C1), a closing paragraph on which holder enters which point and the private services taking no kit (N49).
- summary.md: decision 7, the three ports, the factories, the verdict readers, 9 crates, the private-lines paragraph (J3).

## Shared-file changes needed (not edited)

1. tm-entries.md:91: add `"idiomatic-sh-ryo-measure"` to screen's `allowed-packages` (E2; the same holds for every crate whose
   IMPORTS gained measure: execute :99, cross_file :107, lint :155, ...).
2. checks/dataflow_paths.py `_LINT_PARTS`: add `"ryo_screen::domain::price::service::PriceService::new"`,
   `"ryo_screen::domain::clauses::service::ClausesService::new"`, `"ryo_screen::domain::witness_run::service::WitnessRunService::new"`
   (and every other PROFILING-injected part's factory the probe already composes), so the edges' `builds` edges reach them (K1).
3. profiling-beads/9-screen.md:47-50: "each gain `pub(crate) fn new(I)` .. built by the use case's `new` from a clone of the kit"
   contradicts PATTERN.md section 9 rule 1 ("hands a clone to nothing it builds"); change to "take no kit; the points are entered
   by the holder that calls them" (as this crate's api.txt and sheet now say).
4. inbound/lint (another crate's folder): `print_measurement` must print `literal_positions`, `requirement_programs` (and execute's `distinct_pairs`, `visit_projects`, `bound_proofs`, `requirement_bindings`, `certified_pairs`) from execute's `ScanCounters`/`ScanScratch::open_counters`, as build 139's sdk measure.rs:18-30; lint sheet.md:620 ("not reachable") is withdrawn by them.
5. Observation for the other application crates' reviewers: execute and project also list their injected parts under USE CASES
   (`ScreeningPass`, `CrossFileSpread`); handled in their own recheck files.


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| E2 | PASS | tm-entries.md:93 (allowlist gains `idiomatic-sh-ryo-measure`) |
| K1 | PASS | checks/dataflow_paths.py:22-24 (`_LINT_PARTS`); dataflow.dot:60 (3 `builds` edges, from `ryo_cli::resources::run`, `ryo::linter::Linter::new`, `ryo::query::run`); also :57, :63 for clauses and witness run |
| N31 | PASS | inbound/lint/api.txt:227, sheet.md:453, :620, brief.md:61 (`print_measurement` prints every build-139 key from execute's `ScanCounters`/`open_counters`; `project=` and `worker_cpu` with `CrossFileAnswers.workers_cpu`); tests.tsv:213 `print_measurement_prints_every_check_session_key` |
