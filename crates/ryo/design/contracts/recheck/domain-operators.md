# RECHECK 29 Nov: domain/operators

Bead ryo-fmx3.1.13.23.4.166.5 (locked spec profiling-beads/5-operators.md); epic ryo-fmx3.1.13.23.4. Judged fresh against
REVIEW-CHECKLIST.md A-N. Paths are relative to `domain/operators/` unless named. Line numbers are after the fixes below.

Scripts run from the contracts folder, 29 Nov: check-plain, check-types, check-di, check-files, check-graph, check-workorders,
check-quotes, check-ledger, leaks, dataflow, coverage, `profiling.py static domain/operators`: nothing printed for the crate
(before and after the fixes). Stub workspace (`stub-workspace.py` into a scratch dir, `RUSTFLAGS='-D warnings' cargo check` of all
31 packages with the probe, `--all-targets --offline`): 0 errors, 0 warnings, before and after the A2 rename below.

"pages": the line's script reads a built crate or a run (`profiling.py outputs`, `gate-compare.py`, `price-root-split.py`, G5
`nm`); judged PASS when the work order carries the command with its bar and nothing on the pages stops the measure.

| # | Result | Decided by |
|---|---|---|
| A1 | PASS | api.txt:56 USE CASES, :400 PORTS, :451 FACTORIES, :514 NO LONGER PUBLIC |
| A2 | PASS (fixed) | prepare/, run/, operator_catalog/, compare/ one trait each named for the dir; kernels/interface.rs had two roots for the rules (`KernelRuns<S>: Kernels`, so the one non-handle was `KernelRuns`, not `Kernels`: interface-shape, kind-suffix); now `Kernels<S>` with its handle `KernelPrepare` (api.txt:374-377) |
| A3 | PASS | api.txt:400-450 `PlanInputs<S>`, `Resources`, declared here because `Run` uses them |
| A4 | PASS | stub compile 0/0; run/fixtures/contract.rs |
| A5 | PASS | api.txt:514 on, with reasons |
| A6 | PASS | one `new` per service (api.txt:454, 458, 462, 466, 495, 504); `with` is the swap builder of the one kernels adapter |
| A7 | PASS | brief.md:104 listing-diff |
| B1 | PASS | check-plain.py |
| B2 | PASS | check-plain.py |
| B3 | PASS | check-types.py |
| B4 | PASS | stub compile 0/0; every argument struct with fields (REVIEW 29 Nov B4) |
| B5 | PASS | `NodeRows`, `FactRows`, `HeldRows` name store handles, no rows/columns/slots layout (sheet section 9) |
| C1 | PASS | api.txt:454, 458: kernels, comparisons, stops and kit through `new`; brief.md:53-61 |
| C2 | PASS | check-di.py (FileBuffers::store pub(crate), operators 5.10) |
| C3 | PASS | `Prepare::prepare(&LogicalProgram, &mut impl Intern)`, `Run::run(plan, node, buffers, inputs, resources)`: the lend within one call (PATTERN.md 7) |
| C4 | PASS | `PrepareService<K, C, I>`, `RunService<K, T, I>` three collaborators each (form A); others one |
| C5 | PASS | only `&mut dyn TableFill` (the fill sink); static-domain-interfaces |
| C6 | PASS | services named only by compositions |
| C7 | PASS (fixed) | run/fixtures/contract.rs (tests.tsv); tests.tsv:247 `swapped_kernel_answers_its_operator`, :248 `proceeding_stops_keep_findings` |
| D1 | PASS | tm-entries.md:57 `domain-operators` |
| D2 | PASS (fixed) | check-files.py; sheet 5t now lists kernels/ and stops/ (sheet.md:627-644), profile/ gone; moves.tsv rows for both concepts |
| D3 | PASS (fixed) | sheet 5t: each concept interface.rs + service.rs, kernels/interface.rs one interface plus its handle |
| D4 | PASS | 34 item directories, no catch-all |
| D5 | PASS | check-graph.py; sheet.md:916 = brief.md:66 + measure |
| E1 | PASS | tm-violations.md V4, V18, V29, V34, V35, V62, V80 FIXED |
| E2 | PASS | tm-entries.md:56-57 |
| E3 | PASS | tm-entries.md:59 `operator-meaning-once` (line 69) re-pointed; item-fixtures (line 62) section 2 |
| E4 | PASS | brief.md:99-102: static-domain-interfaces, no-cell-copies, test-only-features drafted (tm-entries.md 5c, 6a-6c) |
| F1 | PASS | sheet section 7 rows 16, 21, 22, 30, 32, 36, 41, 42, 43, 12, 20, 25, 37, 38 with listing items; 23 by `subject_scope`, `AdmittedSubjects` (api.txt:94, 418; sheet.md:547); 13 parked; 34, 47 lost; 3, 35 shared (section 7 prose) |
| F2 | PASS | readers borrow (`NodeRows<'b, S>`), no owned cell list (M6 REMOVED), no-cell-copies |
| F3 | PASS | tests.tsv:175 `crossings_per_kernel_run`, :179 `allocations_independent_of_cell_count` |
| F4 | PASS | brief.md:84-98: gate cells, bar-cell rule (nf139), G1 +0.2%, variant C, no column copies, row 13 OWED (= gate-outcome.md:441, 445, 446) |
| G1 | PASS | sheet section 8: `kernels`, `graphs` restored; lint images unchanged |
| G2 | PASS | `RunCounts` kept (execute's node counters, P32/P33); the STEP-COSTS split is now METER rows of `operators.kernel.<word>` (sheet 8, superseded row) |
| H1 | PASS (fixed) | sheet.md:16-23 "what an operator call means"; the ledger clause marked superseded |
| H2 | PASS | L12-L15, L17, L23 ONE-CRATE (levers.md); L7 parked (row 13, brief.md:91-98); L30 (a new operation) is additive by nature, a new `OperatorCall` variant, and L45 split-first: neither is an existing lever this build carries |
| I1 | PASS | check-workorders.py |
| I2 | PASS (fixed) | coverage.py; brief.md:12 counts from the file (876 rows) |
| I3 | PASS (fixed) | tests.tsv:245-248; brief.md:71-73 counts |
| I4 | PASS (fixed) | brief.md:53-56 listing counts; :105 test count; :114-118 gate lines with values and absolute paths (no `REV`, `OUTDIR`) |
| I5 | PASS | stub workspace 0/0 |
| J1 | PASS | check-quotes.py |
| J2 | PASS | check-ledger.py |
| J3 | PASS (fixed) | summary.md: no `Profile`; `Kernels<S>`/`KernelPrepare`, `Stops<S>`, `OperatorsPoint`; `FileBuffers::store` shown private; factories with the kit |
| K1 | **FAIL** | dataflow.dot (after the fixes): `KernelsService::new` and `StopsService::new` have no `builds` edge from any edge entry; checks/dataflow_paths.py `_LINT_PARTS` omits them, though its probe composition builds both (dataflow_paths.py:379). Shared change 1 |
| K2 | PASS | dataflow.py: 0 failures |
| K3 | PASS | probe in the stub check, 0/0 |
| L1 | PASS | leaks.py (`StopAnswer::Proceed`, not `Go`) |
| L2 | PASS | leaks.py |
| L3 | PASS | leaks.py; relations are `RelationInput` numbers |
| L4 | PASS | leaks.py, check-graph.py |
| M1 | PASS | relations are numbers the plan gives (`RelationInput`), filled by `PlanInputs::fill` |
| M2 | PASS | `fill` is the implementer's: any backing library can fill a relation |
| M3 | PASS | `RunPhase::AfterLastFile(AdmittedSubjects)` runs repository-wide answers |
| M4 | PASS | `Prepare` and `Run` are separate calls; a phase before per-file needs no shape change |
| M5 | PASS | operators carry every argument (B4) |
| N1 | PASS (pages) | brief.md:149-151 |
| N2 | PASS (pages) | brief.md:149-151 |
| N3 | PASS | n (P3 ops n) |
| N4 | PASS | n |
| N5 | PASS | n |
| N6 | PASS (pages) | brief.md:149-151 |
| N7 | PASS (pages) | brief.md:124-125 |
| N8 | PASS (pages) | brief.md:124-125 |
| N9 | PASS (pages) | brief.md:124-125 |
| N10 | PASS | n |
| N11 | PASS (pages) | brief.md:149-151 |
| N12 | PASS | brief.md:115 PRICE_BY_CRATE over the five workloads |
| N13 | PASS (pages) | brief.md:149-151 |
| N14 | PASS (pages) | brief.md:149-151 |
| N15 | PASS (pages) | brief.md:149-151 |
| N16 | PASS (pages) | brief.md:149-151 |
| N17 | PASS (pages) | brief.md:149-151 |
| N18 | PASS (pages) | brief.md:149-151 |
| N19 | PASS (pages) | brief.md:149-151 |
| N20 | PASS (pages) | brief.md:149-151; G3 brief.md:116 |
| N21 | PASS (pages) | brief.md:149-151 |
| N22 | PASS | tests.tsv:179 `allocations_independent_of_cell_count`; brief.md:106 `--test allocation` |
| N23 | PASS | tests.tsv:175 `crossings_per_kernel_run` |
| N24 | PASS | n |
| N25 | PASS (pages) | brief.md:149-150 |
| N26 | PASS (pages) | brief.md:149-150 |
| N27 | PASS (pages) | brief.md:149-150 |
| N28 | PASS (pages) | domain: 0 |
| N29 | PASS (pages) | no I/O: 0 |
| N30 | PASS | n |
| N31 | PASS | feeds `RunCounts` to execute, which prints it (P32 ops n) |
| N32 | PASS | n here; execute emits node counters from `RunCounts` |
| N33 | PASS | brief.md:135 OWNS P34; kernel points carry rows in and out (locked spec) |
| N34 | PASS | stops fired = `operators.run` calls less `operators.kernel.*` calls (locked spec); `StopAnswer` |
| N35 | PASS | brief.md:136 N and 4N |
| N36 | PASS | brief.md:136 `kernels`, `graphs`, `prepare/*`, `run/*`, one per kernel, public `new` with `Kit::all_off()` |
| N37 | PASS | n (P38 ops n) |
| N38 | PASS (pages) | brief.md:149-151 |
| N39 | PASS (pages) | brief.md:149-151 |
| N40 | PASS (pages) | brief.md:124-125 |
| N41 | PASS (pages) | brief.md:124-125 |
| N42 | PASS | tests.tsv:245 `operators_enters_every_point` |
| N43 | PASS (pages) | brief.md:124-125 |
| N44 | PASS (pages) | brief.md:124-125 |
| N45 | PASS (pages) | brief.md:124-125 |
| N46 | PASS (pages) | brief.md:124-125 |
| N47 | PASS (pages) | brief.md:124-125 |
| N48 | PASS | reads no run counter clock; `RunCounts` are counts (locked spec Not checked) |
| N49 | PASS | api.txt:454, 458, 462, 466, 495, 504 each `I: Instruments` |
| N50 | PASS (fixed) | api.txt:385-398 `OperatorsPoint`, `From`; brief.md:125 and sheet PROFILING names closed (`<word>`, `<function>`) |
| N51 | PASS | brief.md:126-133 seven per-row/element/token places |
| N52 | PASS (fixed) | brief.md:134 (was cut mid-word) = locked spec rows 1, 5, 13; sheet 5t and moves.tsv now carry kernels/ and stops/ |
| N53 | PASS (fixed) | brief.md:119-122 DO NOT: no clock or counter outside the kit; moves.tsv:588 step_clock left behind |
| N54 | PASS (pages) | brief.md:117 G4 + G5 symbols; G1 brief.md:115 |
| N55 | PASS | brief.md:137-145 a landing-gate line per per-step point |
| N56 | PASS | brief.md:123-151 |
| N57 | PASS | sheet.md:916, brief.md:66, :146 |
| N58 | PASS (fixed) | none on the listing; `profile` feature, take_counters export and profile/ removed from brief, moves, api comment and sheet |
| N59 | PASS (pages) | brief.md:151 |

**Crate: FAIL on K1 only**, which needs the shared change below; every other line PASS after the fixes.

## Fixes made (each tagged `[changed: RECHECK 29 Nov: <line>: ..]`)
- api.txt:374-377, 454-459, 496-502 (A2, D3): `Kernels` -> `KernelPrepare` (the prepare half, a handle), `KernelRuns<S>` ->
  `Kernels<S>` (the root, named for kernels/); bounds updated; no other crate names either (grep); stub compile 0/0.
- api.txt FACTORIES comment (N58): no feature exports the counters; `KernelRun` public in kernels/kernel_run/.
- brief.md:12 (I2) move counts; :24-26, :32-37 (N52, N58, D2) profile.rs left behind, Exec::step head -> kernels/service.rs,
  known/emptyprop -> stops/service.rs, the new kernels/ and stops/ files; :53-61 (I4, D2, N52, N58) listing counts, files with
  kernels/ and stops/, no profile/, KernelRun public; :67-69 (N58) no `profile` feature; :71-73, :105 (I3, I4) test counts;
  :81 (N58) no step clock; :114-118 (I4, N54) gate commands with values and absolute paths, G5 symbols in the nm line;
  :120-122 (N53, N58) DO NOT without the ledger exception; :125 (N50) templated point names closed; :134 (N52) SWAPPABLE PARTS
  completed.
- moves.tsv:3, 234, 285, 312, 712 (N58) the profile feature gone; :4-5 (D2) + kernels, stops module files; :588 (N53, N58)
  step_clock left behind; :644 (D2, N52) -> kernels/service.rs; :713, :721 (D2, N52) -> stops/service.rs; 14 new rows for
  kernels/ and stops/ files.
- tests.tsv:246-248 (C7, I3, N52): `run_enters_its_points`, `swapped_kernel_answers_its_operator`, `proceeding_stops_keep_findings`.
- summary.md (J3): `Profile` block replaced by `KernelPrepare`, `Kernels<S>`, `Stops<S>`, `OperatorsPoint`; `FileBuffers::store`
  private; factories with the kit.
- sheet.md (D2, H1, F1, N50, N52): 5t tree (PrepareService, RunService lines; run/types.rs; kernels/ and stops/ in place of
  profile/); Owns' ledger clause superseded; section 7 row 42; PROFILING section names closed and swappable parts completed.

## Shared-file changes needed (not edited)
1. checks/dataflow_paths.py `_LINT_PARTS` (after `"ryo_operators::run::service::RunService::new",`): add
   `"ryo_operators::kernels::service::KernelsService::new",` and `"ryo_operators::stops::service::StopsService::new",` (K1).


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| K1 | PASS | checks/dataflow_paths.py:18-19 (`_LINT_PARTS`); dataflow.dot:374 (3 `builds` edges, from `ryo_cli::resources::run`, `ryo::linter::Linter::new`, `ryo::query::run`); `StopsService::new` dataflow.dot:391 |
