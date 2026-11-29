# domain/programs: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.148)

Brief: `briefs/rereview.md`. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md, checks/review-prechecks.md, dataflow.md,
leaks.md, gate-outcome.md, stub-compile.md, tm-entries.md, tm-violations.md, and this crate's sheet.md, api.txt, summary.md,
brief.md, moves.tsv, tests.tsv. Code read at 2a207464c (build 139): `executor/src/check_session.rs` 40-140, 245-345, 545-710,
860-1000; `check_session/shared.rs`; `check_session/replay/batch.rs` 215-240; `check_session/refusal.rs` 1-45.

**The main finding.** mechanisms.md M8-M11 (owner, 29 Nov: "take what we already learned and just put it into a sensible
architecture") reverted four of this crate's picks, and the MOVE pass wrote a MOVE line under each decision, but the listing,
the summary, the work order, moves.tsv and tests.tsv still built the withdrawn design: every binding made once at load
(`Programs::reads`, `input`, `crossings`), one prepared plan for the whole load (`Programs::plan`), "a worker binds nothing"
(summary promise 4), "no group-of-two threshold" and the frozen set in PERF TO HOLD, and moves.tsv row 31 "bind: made once at
load". Execute's listing already says its `open` "binds the worker's programs and merges its reader plan" (execute api.txt:49)
and its sheet says "programs owns the binding code and execute calls it at `open`" (execute sheet.md:809), but this listing
offered no binding call. The revision adds the binding as a second concept, `bind/` (`Bind::bind`, `BindService<E: BindEnv>`,
`BoundPrograms`), keeps in `Programs` only what build 139 makes at load, and moves the per-worker reads onto `BoundPrograms`
(sheet section 5r).

## Scripts run (29 Nov; no stub workspace, no cargo, per the brief)

| script | before (programs lines) | after (programs lines) |
|---|---|---|
| check-plain | 0 | 0 |
| check-types | 0 | 0 (`ryo_programs::LanguageNumber` printed while execute and screen still name it: needs other crates) |
| check-quotes | 0 (1666 checked) | 0 (1677 checked: the 11 quotes of sheet 5r added) |
| check-graph | 0 | 0 |
| check-di | 0 | 0 |
| check-files | 4 (moves.tsv 14, 15, 43, 44: `acceptance.feature`, `acceptance.rs`) | 0 |
| check-workorders | 1 (brief.md:67, a prose DONE WHEN line) | 0 |
| coverage | 0 | 0 |
| tests-coverage | 0 | 0 |
| leaks | 0 | 0 |
| dataflow | 0 | 3 path steps of `checks/dataflow_paths.py` name the old listing (path a step 7 and path b step 8: `LoadService::new` given `PrepareService`; path a step 40: `Programs::emit` carrying `BoundEmit`): needs other crates |
| decisions | 0 | 0 (8.10 counted open) |
| check-ledger | 0 | 0 |

The stub compile and the probe were not run (brief). A4, A5, B4, I5 and K3 below are judged from stub-compile.md's last
result (29 Nov re-run: 29 crates, 0 errors, 0 warnings; dataflow.md: probe 0 errors, 0 warnings) and my reading of the revised
listing; the revised listing removes items execute, screen, lint, the SDK, the command line and the probe still name, so the
reconcile pass's stub compile fails until the "Needs other crates" list below is applied.

## A1..L4

| check | before | fix | after |
|---|---|---|---|
| A1 | PASS: api.txt has `# USE CASES`, `# PORTS`, `# FACTORIES (not a contract)`, then `# NO LONGER PUBLIC` | none | PASS |
| A2 | FAIL: the binding code M8 gives this crate (execute api.txt:49, sheet.md:809) had no use case on the listing; `Programs::{plan, reads, reads_unclaimed, input, input_unclaimed, crossings}` were made at load under picks 2, 3 and 7, withdrawn (sheet 10, MOVE lines) | `Bind` (one trait, one method `bind`) in `bind/interface.rs`; `BoundPrograms` (plan, emit, reads, input, crossings) its answer; the six `Programs` reads gone; `Programs::emit` answers plan's `PlanEmit` (the rule's own plan, as build 139's per-query `emits`) | PASS: two use cases, `Load::load` and `Bind::bind`; every other public type is reached from their signatures (`LanguageNumber`, reached by none once a binding is per language, left the crate) |
| A3 | FAIL: PORTS held `CrossingOutput`, a struct, not a port this crate uses (api.txt:113) | moved to USE CASES (`BoundCrossing.output` reaches it); PORTS "none" | PASS |
| A4 | PASS (stub-compile.md, 29 Nov re-run: 0 errors, 0 warnings) | the new items are complete: every type in `Bind`, `BoundPrograms`, `BindEnv`, `LoadEnv::Profile` is defined on a listing (check-types 0 for programs) | PASS by reading; joint stub compile pending the reconcile pass |
| A5 | PASS: 1 private item with its reason (`Programs::accepted`) | the removed items are listed under NO LONGER PUBLIC as "REVIEW 29 Nov, not in the crate", each with where it went (the stub writes none of them) | PASS by reading |
| A6 | PASS: one factory, `LoadService::new`, called by the edges (dataflow.md rows 7, 8) | `BindService::new`, the one factory of `bind/`, called by the edges (needs edges/sdk, edges/cli) | PASS on this listing |
| A7 | PASS: DONE WHEN line 1 runs `checks/listing-diff.py` | the line's trailing prose (an alternative "may stand in") removed | PASS |
| B1 | PASS (check-plain 0) | `BindLanguage::{Claimed, Unclaimed}` for the tip's `parser: Option<&L>` | PASS (check-plain 0) |
| B2 | PASS (check-plain 0) | none | PASS |
| B3 | PASS (check-types 0) | none here; `LanguageNumber` must stop being named by execute and screen | PASS for this listing (check-types prints only the other crates' use of the removed `LanguageNumber`) |
| B4 | PASS (stub compile) | new enums list their variants; new structs their fields or are values with private fields | PASS by reading |
| B5 | PASS: no layout word in a signature | none | PASS |
| C1 | FAIL: the load calls operators' `Profile::query` (api.txt DATAFLOW comment, "privately") but `LoadEnv` named no `Profile`: an uninjected collaborator | `LoadEnv::Profile: ryo_operators::Profile + Send + Sync`; `LoadService::new(E::Parse, E::Lower, E::Profile)`; `Prepare` moves to `BindEnv` (load prepares nothing, M8) | PASS |
| C2 | PASS (check-di: no programs line) | `bind` takes no store and no factory | PASS (check-di 0) |
| C3 | PASS: `load` takes the request; reads take a rule | `bind` takes the programs, the request (language, rules) and the worker's dictionary, as operators' `Prepare::prepare` takes it; the dictionary-as-argument exception is decision 10 (owner) | PASS, subject to decision 10 |
| C4 | PASS: `LoadService<E: LoadEnv>` (form B) | `BindService<E: BindEnv>` (form B: two other crates' services) | PASS |
| C5 | PASS: no `dyn` | none | PASS |
| C6 | PASS: no concrete type named | none (the edge passes `ProfileService` and `PrepareService`) | PASS |
| C7 | PASS: tests.tsv `observing_rule_parses_once` drives load through a fixture `Parse` | `load_records_each_rule_text` (fixture `Profile`), `one_lowering_per_catalog_group` (fixture `Lower`), `observing_rule_parses_its_producers_again` (fixture `Parse`) | PASS |
| D1 | PASS: `domain-programs`, spec `idiomatic.arch/domain` (tm-entries.md:82) | none | PASS (its description needs updating: needs other crates) |
| D2 | FAIL (check-files, 4): moves.tsv 14, 15, 43, 44 placed `load/acceptance.feature` and `load/acceptance.rs` in a domain crate | the scenarios are rows of `load/service_test.rs` (moves.tsv and tests.tsv destinations; brief file list); sheet 5t Files gains `bind/` | PASS (check-files 0) |
| D3 | PASS: `load/` interface.rs + service.rs, no I/O | `bind/` the same; `BoundPrograms` a value in `bind/bound_programs/value.rs` | PASS |
| D4 | PASS: no catch-all name | none | PASS |
| D5 | PASS (check-graph 0; IMPORTS = MAY IMPORT) | none | PASS |
| E1 | PASS: V6, V20, V45, V81 FIXED (tm-violations.md) | none | PASS |
| E2 | PASS: `crate-programs`, `domain-programs` at `crates/domain/idiomatic-sh-ryo-programs` (tm-entries.md:81-82) | none here; their descriptions ("prepared once, frozen and shared by every worker"; "one concept, `load/`") are stale: needs tm-entries.md | PASS |
| E3 | PASS: no trunk rule names an old path of this concept (tm-violations.md section 3 row: none) | none | PASS |
| E4 | PASS: `static-domain-interfaces`, `env-beside-struct`, `no-cell-copies`, `test-only-features` drafted (tm-entries.md sections 5d, 6) | `env-beside-struct` must also admit `BindEnv` in `bind/service.rs` (tm-entries.md:335 lists `LoadEnv`): needs tm-entries.md | PASS |
| F1 | FAIL: sheet 7 row 8 kept by "no group-of-two threshold" and row 13 by "bound once at load" (both withdrawn, M9, M8); rows 25, 32, 41 "inside load" | rows 8, 13, 25, 32, 41, 49 restated: row 8 by `load`'s catalog grouping as build 139; row 13 not carried (parked; a second `Bind` later); 25, 32, 41 inside `Bind::bind` | PASS |
| F2 | PASS: no cell held | none | PASS |
| F3 | PASS: touches no hot data (brief 4) | none | PASS |
| F4 | FAIL: PERF TO HOLD claimed row 13's frozen set (M8 parks it) and row 8 "no group-of-two threshold" (M9 keeps it); EXPECTED IMPROVEMENTS counted RUF100's 64 ms re-lowering (M11 keeps it) | rewritten: rows held as build 139 has them; bar-cell rule and G1 +0.2% kept; the one improvement this crate still carries (the empty epoch and the SDK's second admission, Python start-up about 299 ms, estimate) with its cell; gate-outcome.md's 235 ms and ten-worker targets named as owed by no crate until gate-outcome.md is restated | PASS for the work order; gate-outcome.md lines 96-97, 101, 164-165, 172 need restating (needs other crates) |
| G1 | PASS: benchmarks reach programs only through the SDK (sheet 8) | none | PASS |
| G2 | FAIL: sheet 8 said `clocks.prepare` becomes "one clock around `load`", dropping the per-worker half build 139 times at check_session.rs:914 and :991 | two halves, as today: around `load` (lint) and around `Bind::bind` in execute's `open` (execute's `ScanClocks`, M18) | PASS (execute's clock placement: needs execute) |
| H1 | FAIL: "made once before the first file, frozen, and read by every worker": an "and", and the withdrawn mechanism | "A request's rules made ready to run, from their text to each worker's bound plan." | PASS |
| H2 | FAIL: the binding lever (M8) and the plan merge (M9) lived on no listing, so the later frozen-set iteration had no home | the levers this crate carries (rows 1, 8: `load/service.rs`; the binding and merge, M8/M9: `bind/service.rs`; the producers' re-parse, M11: `load/service.rs`) change inside this crate; sheet 7 aim-3 note | PASS |
| I1 | FAIL (check-workorders): brief.md:67 not a command; brief's DECIDED lines and DO NOT restated withdrawn picks (8.2, 8.4, 8.5, 8.7; "split the one plan per rule") | DONE WHEN gate lines are commands (`price-root-split.py`, `landing-gate.sh`); DECIDED lines carry the MOVE outcome; DO NOT restated against M8-M11 | PASS (check-workorders 0) |
| I2 | PASS (coverage 0) | rows 30, 31, 32, 39 re-pointed to `bind/`; row 32 from execute's scan_scratch to programs' `bind/service.rs`; 6 new-file rows; check_session/shared.rs left with plan (coverage refuses two claims; plan's rows 109-110 are the reconcile's) | PASS (coverage 0) |
| I3 | FAIL: 4 rows proved withdrawn mechanisms (`observing_rule_parses_once`, `one_plan_across_catalogs`, `nothing_changes_after_load` "two loads give the same reads", `crossings_equal_tip` at load) | rewritten to build 139's mechanisms; 5 rows added (two binds equal, equal steps shared per worker, the binding's refusal sentences, the `BoundPrograms` doctest, `Profile` per rule) | PASS (tests-coverage 0) |
| I4 | FAIL: DONE WHEN line 1 ended in prose offering an alternative; line 7 prose | both rewritten as commands with the expected result after them | PASS |
| I5 | PASS (stub-compile.md 29 Nov re-run: 0 errors, 0 warnings) | none run (brief) | pending the reconcile pass's stub compile, which fails until execute, screen, lint, sdk, cli follow (list below) |
| J1 | PASS (check-quotes 0) | 11 quotes added in sheet 5r | PASS (check-quotes 0, 1677 checked) |
| J2 | PASS (check-ledger 0) | none | PASS |
| J3 | FAIL: summary showed `LoadService<P, L, O>` and `new(parse, lower, prepare)` against api.txt's `LoadService<E: LoadEnv>`; promise 4 "a worker binds nothing"; PORTS showed `CrossingOutput` | summary's API, promises and enforcement table rewritten to the listing; decision 10 added | PASS |
| K1 | PASS: dataflow.dot nodes Load, LoadEnv, LoadService, `LoadService::new` match the listing | dataflow.py re-run: Bind, BindEnv, BindService, `BindService::new` are nodes (dataflow.dot n157-n160) | PASS |
| K2 | PASS (dataflow 0) | none in `checks/` (the paths are the reconcile's) | FAIL until `checks/dataflow_paths.py` steps a7, a40 and b8 follow the listing (needs other crates) |
| K3 | PASS (dataflow.md: probe 0 errors, 0 warnings) | none run (brief) | pending: the probe's `l3_load`, `l9_rows_report`, `x_scan_body` name `Programs::plan`, `Programs::emit(..).node`, `LanguageNumber` |
| L1 | PASS (leaks 0) | no language name added (the test row says "benchmark pack") | PASS (leaks 0) |
| L2 | PASS (leaks 0) | none | PASS |
| L3 | PASS: relations named only through `Relation`/`RelationName` from relations | none | PASS |
| L4 | PASS (check-graph 0; no benchmark path read) | none | PASS |

Fails before: 13 (A2, A3, C1, D2, F1, F4, G2, H1, H2, I1, I3, I4, J3). Fails after, on this crate's own files: 0. Pending on
other crates: K2 (the paths file), and A4, A5, B4, I5 and K3 until the reconcile pass's joint stub compile and probe.

## Needs other crates (for the reconcile pass; I edited none of them)

1. **application/execute.** `ScanEnv` gains `type Bind: ryo_programs::Bind`, `ScanUseCaseImpl::new` takes it; `ScanWorkers::open`
   calls `Bind::bind(programs, BindRequest { language, rules }, scratch dictionary)` once per worker for each language among its
   files (and once for unclaimed files), as build 139's visit binds per (shard, reader), and keeps each `BoundPrograms` in the
   scratch; `PlanInputs` answers from `BoundPrograms::input`, `run` from `BoundPrograms::plan()` and `emit(rule).node`, the file's
   reads from `BoundPrograms::reads(rule)`; `FileLanguage::Claimed(ryo_programs::LanguageNumber)` and `ScanLanguage`'s number
   become execute's own language number (programs no longer defines one); moves.tsv row for line 950 ("domain/programs' load")
   says `Bind::bind` at `open`; the `clocks.prepare` half around `bind` is `ScanClocks` (M18).
2. **application/screen.** `ScreenLanguage.number: ryo_programs::LanguageNumber` goes; `prepare_screens` (per worker at `open`,
   M14) reads the worker's `BoundPrograms` (`reads`, `plan`) instead of `Programs::reads(rule, language)` and `Programs::plan()`
   (screen sheet.md: 6 `Programs::plan`, 4 `Programs::reads`).
3. **application/project.** `Programs::cut` and `Programs::symbols` unchanged; any read of `Programs::crossings` or the plan's
   nodes goes through the worker's `BoundPrograms` (project sheet.md names `cut`, `symbols`: no change expected; check).
4. **inbound/lint.** Headings: `Programs::emit(rule)` now answers plan's `PlanEmit` (the rule's own plan's emit, key names), not
   `BoundEmit`; the `RunReport` columns come from a worker's `BoundPrograms::plan().shape(emit.node)` or from plan's
   `JudgedQuery.headings` (dataflow.md path a row 40).
5. **edges/sdk, edges/cli.** Compose `BindService::<E>::new(LowerService, PrepareService)` and hand it to execute's
   `ScanUseCaseImpl::new`; `LoadService::new` takes `ProfileService` in place of `PrepareService` (`LoadEnv::Profile`).
6. **domain/plan.** Its review (same round) already lists `PlannedRule.steps` (the split per rule, lower.rs:175-204) and
   `Lower::logical(&Plan, &[RuleOrdinal], then(&LogicalProgram, &StepNodes))` (the per-worker merge), which `Bind::bind` calls.
   Its moves.tsv row 110 (check_session/shared.rs 1-41 and 64-84 to execute's scan_scratch) should go to programs'
   `bind/service.rs` (M8: "programs owns the binding code"), or be left behind where `PlanInput::Hosted` replaces the host
   aliasing; and its rows 93-94 (lower.rs 90-115, 120-205) say "the per-rule driver goes", which M9/M11 keep (`lower` lowers a
   rule alone with its producers).
7. **domain/operators.** None: `Prepare::prepare(&LogicalProgram, &mut impl Intern)` per worker (operators api.txt `PreparedProgram`
   MOVE line) is what `Bind::bind` calls; `Profile` is what `LoadEnv::Profile` names (add `Send + Sync` to the trait if the
   reconcile prefers it there).
8. **checks/dataflow_paths.py** (the probe and the paths): path a step 7 and path b step 8 (`LoadService::new` given
   `ProfileService`), path a step 40 (`Programs::emit` -> `PlanEmit`; the node from `BoundPrograms::emit`), `l3_load` (unchanged
   request), `l4_screens` (no `LanguageNumber`), `l9_rows_report` and `x_scan_body` (`programs.plan()` and `emit(..).node` become a
   `BoundPrograms` from `Bind::bind`).
9. **tm-entries.md.** `crate-programs` description ("prepared once, frozen and shared by every worker") and `domain-programs`
   ("one concept, `load/`") restated; `env-beside-struct` (section 5d, line 335) admits `BindEnv` in `bind/service.rs`.
10. **gate-outcome.md.** Lines 96-97, 101, 164-165 and 172 credit programs with the frozen set (row 13) and RUF100's re-lowering
    (64 ms); M8 parks the first and M11 keeps the second. Restate: programs carries the empty epoch and the second admission only
    (Python start-up about 299 ms, estimate), and the ten-worker targets belong to the later frozen-set iteration.
11. **PATTERN.md section 7**, if the owner accepts decision 10: "a domain call that interns takes `&mut impl Intern`".

## Owner questions

- **8.10 (new, open): the worker's dictionary as `bind`'s argument.** `bind` interns crossing words into the worker's dictionary,
  which execute's scratch owns; PATTERN.md section 7 says no method takes a dictionary layer as an argument of its own.
  **Recommend: take it as `&mut impl Intern`, the exception operators' `Prepare::prepare` already has, written into PATTERN.md
  section 7**; the other way, execute interning the words, splits the binding code over two crates, which M8 rules out.
