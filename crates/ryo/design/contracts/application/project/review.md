# Re-review: application/project (crate idiomatic-sh-ryo-cross_file), 29 Nov 2026

Bead ryo-fmx3.1.13.23.4.151, brief `briefs/rereview.md`, checklist REVIEW-CHECKLIST.md A1..L4. Read: the crate's api.txt, sheet.md,
summary.md, brief.md, moves.tsv, tests.tsv; PATTERN.md, mechanisms.md, checks/review-prechecks.md, dataflow.md, dataflow.dot,
leaks.md, gate-outcome.md, stub-compile.md, tm-entries.md, tm-violations.md, DECISIONS.md; build 139 (2a207464c) read-only for
`Layout`/`Part` (check_session/project.rs:21-51), `finish_projects` (replay/batch.rs:830-880) and `PairSlots` (batch.rs:18-81, 934).

Scripts run (29 Nov, after the revisions): check-plain, check-types, check-quotes, check-graph, check-di, check-files, check-workorders,
coverage, tests-coverage, leaks, dataflow, decisions, check-ledger. None prints a line for this crate except check-workorders, on the
new `BLOCKED ON OWNER: DECISIONS.md 11.11` line (I1 below). Lines they print for other crates (execute, scheduler, lint, programs,
relations, cli) come from the other reviewers' edits in flight. Not run, as the brief says: stub-workspace.py and cargo. A4, A5, B4, I5 and
K3 are judged from the last compile: stub-compile.md (29 Nov, 0 errors 0 warnings) and dataflow.md line 3 and line 482 (the probe, cold,
`-D warnings`, 0 errors 0 warnings, at 04:01, after this api.txt's last change at 03:48). This review changed no public line, so that
result still stands for this crate until the reconcile pass re-runs it.

## The checks

| Check | Before | Fix | After |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS: api.txt `# USE CASES`, `# PORTS`, `# FACTORIES (not a contract)`, `# NO LONGER PUBLIC` in that order | - | PASS |
| A2 one method per use case, named like it | PASS: `ProjectPopulationUseCase::project_population`, `ReceiveUseCase::receive`, `CrossFileUseCase::cross_file`; every other public line is a type those reach (`Handover` through `Handovers`, `ProjectPopulation` through `RequestProject`, `CrossFilePartial`/`RequestUnread` through `CrossFileAnswers`) | - | PASS |
| A3 ports declared by their user or a named shared crate | FAIL: the crate needs `LanguagePort`, `SchedulerPort`, `StoreFactory` from shared crates; sheet 9 named none of their other users | sheet 9: a "Ports this crate needs" line names each port's crate and users (from the listings) and execute's two ports it implements | PASS |
| A4 an implementer has everything public | PASS (judged: stub compile and probe 0/0) | - | PASS (reconcile re-runs) |
| A5 everything else private | PASS (judged: 0 lines listed private; the NO LONGER PUBLIC lines are old-tree paths) | - | PASS |
| A6 one factory per adapter, only edges call them | PASS: three `new` for three impls (api.txt FACTORIES); dataflow.dot: only `n3`, `n5`, `n13` (edges) `builds` `n23`, `n26`, `n29` | - | PASS |
| A7 built API equals api.txt | PASS: brief DONE WHEN, `listing-diff.py ryo_cross_file` | - | PASS |
| B1 no public Option | PASS (check-plain) | - | PASS |
| B2 no bare primitive | PASS (check-plain; `RequestNumber(pub u32)` is the newtype) | - | PASS |
| B3 one definition per concept | PASS (check-types: none of this crate's defined twice) | - | PASS |
| B4 enums list variants, structs fields | PASS (judged: stub compile; the opaque values `Handover`, `FileHandover`, `ProjectPopulation` have private fields by design) | - | PASS |
| B5 no layout word | PASS: no `rows`/`columns`/`slots`/`Vec<u64>` in a signature; the two `Vec`s are `Handovers(pub Vec<Handover<S>>)` and `CrossFileAnswers.rules` (sheet 9) | sheet 9: "rows cross as `S::Table`" corrected to `S::Packed` / `S::Answers` | PASS |
| C1 long-lived deps through `new` | PASS: language, scheduler and store factory at `CrossFileUseCaseImpl<F>::new`; language at `ProjectPopulationUseCaseImpl::new` | - | PASS |
| C2 no store across a use-case or port method | PASS (check-di) | - | PASS |
| C3 methods take what they act on | PASS: `receive(FileHandover, &mut ScanScratch)`, `cross_file(CrossFileRun, Handovers)`, `project_population(&Programs, ProjectInputs)` | - | PASS |
| C4 generics; one Env past three deps | PASS: `CrossFileUseCaseImpl<F>`: two `Arc<dyn ..Port>` (form C) and the factory (form A), three deps, no other crate's service | - | PASS |
| C5 `dyn` only once per call or file, never on a domain trait | PASS: the two ports (per project or job batch), `CrossFileRun.budget` (per rule), `ProjectInputs.observe` (the language's `FileProject`, as execute's `ScanFile.observe`) | - | PASS |
| C6 only edges name concrete types | FAIL: the DATAFLOW CALLS line named `Description` and `Profile` but not how they are reached, a choice left to the builder | api.txt DATAFLOW comment and brief header: both through their unit services `DescriptionService`, `ProfileService` (no state, `Default`), as relations' header allows ("or names the service") | PASS |
| C7 a fixture drives the crate | PASS: tests.tsv `cross_file_allocates_nothing_per_cell`, `cross_file_crossings_equal_the_cells_read` (fixture language, fixture scheduler, `CountingStore`), `cross_file_contract` | - | PASS |
| D1 spec matches namespace | PASS: tm-entries.md:106 `idiomatic.arch/nu-hex`; brief 6 nu-hex 0.4.0 | - | PASS |
| D2 every file named by its primitive | FAIL (read; the script passed): sheet 5d held a second, contradicting file list (`src/domain/{handover, joined, last_reader, population, repeats}/`); 5t gave `CrossFilePartial`, `PartialPlace`, `RequestUnread` and the acceptance/fixtures files no place | 5d points at 5t; 5t lists the three types in `cross_file/types.rs` and the acceptance and fixtures files; moves.tsv's types.rs row lists them | PASS (check-files) |
| D3 one trait per concept in interface.rs, no I/O in domain | PASS: `population/` (`Population`), `carry/` (`Carry`); the five new concepts follow it | - | PASS |
| D4 no file over the length rule | FAIL: moves.tsv sent about 740 tip lines into `cross_file/use_case.rs` (batch.rs:664-886, session.rs:33-284, hosted.rs:136-185, closed_workers.rs:188-331, readers.rs:249-297, locate, budget) and about 670 into `carry/service.rs` (frontier.rs, readers.rs:1-209, closed_workers.rs:1-140, main's inputs and `uses_of`, reuse.rs), against `idiomatic.arch/file-length` max-lines 400 (screen sheet 5x) | five crate-private concepts, as screen's 5x split: `joined/` (~270), `last_reader/` (~225), `repeats/` (~120), `evaluate/` (~300), `spread/` (~145); `use_case.rs` keeps the driver (~300), `carry/service.rs` ~222. moves.tsv: 13 rows re-pointed, 14 rows added (module files, interfaces, tests); sheet 5t lists each file with its tip ranges; tests.tsv re-points 4 tests to the concept they prove | PASS |
| D5 imports allowed; IMPORTS equals MAY IMPORT | PASS (check-graph; both list the same 11) | sheet 9 prose said "not `plan`"; corrected (J3) | PASS |
| E1 no open tm-violations row | PASS: V2, V16, V32, V43, V78 FIXED | - | PASS |
| E2 crate entries exist at the new path | PASS: tm-entries.md:105-107 include `crates/application/idiomatic-sh-ryo-cross_file`, allowlist of the 11 | aliases keep the old word (`crate-project`): Needs other crates 2 | PASS |
| E3 old-path rules re-versioned | PASS: no rule names `idiomatic-sh-ryo-project` or this concept's executor paths | - | PASS |
| E4 new rules drafted | PASS: `static-domain-interfaces` (tm-entries.md:325), `no-cell-copies`, `test-only-features` (:387-388, 6b-6c); no Env here | - | PASS |
| F1 each live gain names a listing item | PASS: sheet 7 rows 7 and 23 (and 4) each name what keeps them | - | PASS |
| F2 hot data stays in the store | FAIL: the project population is moved as "a store-independent population (plain data)" (moves.tsv population/service.rs row), build 139's `Part.rows: HashMap<String, Vec<u64>>` (project.rs:29-34); `no-cell-copies` (a) refuses an owned cell list in a type, so it cannot be built as written | sheet decision 11, summary decision 11 (open), brief `BLOCKED ON OWNER: DECISIONS.md 11.11` for the two population files only | FAIL: owner decision 11 |
| F3 allocation and crossing tests wherever hot data is touched | FAIL: `ProjectTables::file_tables` writes a file's slice per file with no test; 6n's crossing counters still said `pack == 4` at receive and `lend == 4` per job (M3, M4) | tests.tsv and 6n: `project_tables_allocate_nothing_per_cell`; counters corrected to `pack` at `rows`, `renumber` at the join, `population` per input, no `lend` | PASS |
| F4 PERF TO HOLD | FAIL: it listed K's one-edit and store cells (Django 2,469 -> 475 ms ..) as this crate's improvements; gate-outcome.md assigns K to outbound/cache and inbound/lint | brief 5: "none of its own", K's cells named as cache's and lint's, which this crate must not widen; gate cells, bar-cell rule and G1 +0.2% kept | PASS |
| G1 benchmarks still build and measure the same | PASS: sheet 8; benchmarks sheet decision 1 has the `tm` bench call `Linter::lint` | sheet 8: "times `CrossFileUseCase::run`" corrected to `cross_file` | PASS |
| G2 stderr keys still produced | PASS: `project=` of `CHECK_SESSION` (lint api.txt `print_measurement`) | - | PASS |
| H1 Owns is one thing | FAIL: sheet 1 and api.txt said "the cross-file phase of a request: .. held .., and the cross-file rules run ..", with "and", and "of a request" against ADV's once per call | "the cross-file phase of a lint call", the how in separate sentences (sheet 1, api.txt, summary) | PASS |
| H2 each perf lever changeable here | PASS: release, repeats, the cohort threshold and the population read are private; row 23's subject restriction is named as plan's and operators' (sheet 7) | - | PASS |
| I1 no open choice; DONE WHEN lines are commands | FAIL: brief:73 "at the gate: window-warm.py .." not a command | replaced by the `window-warm.py` and `PRICE_BY_CRATE=1 .. price-root-split.py` commands, lint's form | FAIL: the new `BLOCKED ON OWNER: DECISIONS.md 11.11` (F2) until the owner decides |
| I2 moves cover the concept, sources real | PASS (coverage.py 0 failures; re-run after the re-pointing) | - | PASS |
| I3 every old test carried or said why | FAIL: `compact_slots_preserve_report_order_and_duplicates` (batch.rs:934) tests `PairSlots`, which application/execute/moves.tsv:95 leaves to inbound/lint; its row sent it into `cross_file/use_case.rs`, not a test file | the row says so and is listed for the reconcile pass | FAIL: Needs other crates 1 |
| I4 DONE WHEN runs as written | FAIL: `cargo tree` expected "the 10 crates of 3" (11 with `tree`); the test-list loop read `tests.tsv` relatively and would print `MISSING listing: one answer type`; MAY IMPORT said "no tree" beside "tree (Locate only)"; the forbidden-word grep covered only `src/inbound` | 11 crates and the crate itself; absolute tests.tsv path, `listing:` rows skipped; "no tree" removed; `std::fs|rayon|..` over all of `src/`, `Option<` over `src/inbound` | PASS |
| I5 contracts compile together | PASS (judged: stub-compile.md 0/0) | - | PASS (reconcile re-runs) |
| J1 quotes match | PASS (check-quotes 0 failures) | - | PASS |
| J2 ledger fates | PASS (check-ledger 0 failures) | - | PASS |
| J3 summary matches the listing | FAIL: summary `hosted: &'r [S::Table]` (listing `&'r [S::Packed]`); "exactly 10 crates" without `tree`; "35 boundary tests" (36, FACT 29 Nov); decision 3 "decision 5" (6); callers `receive(handover, store, words)` (DI: `&mut scratch`); "sheet.md (720 lines)". Brief and sheet: "46 public lines: 36 USE CASES" (51: 41), "81 rows" (91), "write no `ryo_cross_file` name" (`ryo_project`); moves.tsv "decision 11.2"/"11.8" (11.3/11.9), "`Reuse` .. goes" (M17 carries it), `partial_files`; sheet 5a, 5b, 5o, 5s, 5t, 9, 11 first-draft lines contradicting api.txt | each corrected in place with a `REVIEW 29 Nov` tag; 5b gains one line listing which of its signatures api.txt supersedes | PASS |
| K1 nodes and edges match | PASS: dataflow.dot `cluster_ryo_cross_file` n18-n29: three use cases, three impls `implements` them, three factories `builds` them; `calls` to `LanguagePort`, `SchedulerPort`, `StoreFactory`, `Profile`, `Description`; `FileHandover` implements `CrossFileSink`, `ProjectPopulation` implements `ProjectTables` | - | PASS |
| K2 dataflow.py | PASS: no failure names this crate | - | PASS |
| K3 the probe type-checks | PASS (judged: dataflow.md:3, :482) | - | PASS (reconcile re-runs) |
| L1 no language concept | PASS (leaks.py) | - | PASS |
| L2 no rule or linter concept | PASS (leaks.py) | - | PASS |
| L3 relations and kinds come from the language | PASS (leaks.py; relations come from `Programs` and the language's project answer) | - | PASS |
| L4 no benchmark pack read | PASS (leaks.py, check-graph) | - | PASS |

Fails before: A3, C6, D2, D4, F2, F3, F4, H1, I1, I3, I4, J3 (12). Fails after: F2 and I1 (owner decision 11.11), I3 (needs inbound/lint).

## Needs other crates (for the reconcile pass)

1. **inbound/lint tests.tsv** takes `2a207464c crates/ryo/crates/executor/src/check_session/replay/batch.rs compact_slots_preserve_report_order_and_duplicates`
   (it tests `PairSlots` and `Work::Pairs`, batch.rs:18-81, which application/execute/moves.tsv:95 leaves to inbound/lint); then this crate's
   tests.tsv row (the one tagged `REVIEW 29 Nov: I3`) is deleted. Both in one edit, or tests-coverage.py fails between them.
2. **tm-entries.md:105-106**: the aliases `crate-project`, `nu-hex-project` and their descriptions ("The `project` crate") keep the old word after
   DECISIONS.md 11.1; rename them `crate-cross_file`, `nu-hex-cross_file`; then this brief's TASTEMAKER line and the summary's table follow.
   (dataflow.py writes the cluster label "project" in dataflow.dot; same rename.)
3. **If the owner takes 11.11 A**: this listing's `ProjectPopulation<'a, S>`, `RequestProject<'r, S>`, `ProjectPopulationUseCaseImpl<F>::new(language, stores)`
   and the `ProjectTables` impl change; inbound/lint (its population call and `CrossFileRequest`), edges/sdk and edges/cli (the composition) and
   checks/dataflow_paths.py (the probe's `l7_cross_file`, population type) change with them.
4. **Test-group file names, every crate**: tests.tsv destinations of the form `<x>_test/<group>.rs` (57 rows here, about 188 across the crates) are not
   a primitive by check-files.py's own rule, which admits `<x>_test/<group>/test.rs`; D2's script does not read tests.tsv. One rule for all crates.
5. **Stub compile and probe**: re-run once for all crates (no public line of this crate changed).

## Owner questions

- **11.11 Where the project population's cells live** (sheet section 10, decision 11; summary decision 11). Recommendation: **A**, the store holds
  them, packed once per (relation, file) as build 139 keys `Part.rows` by file, each file's table made with `Tables::population`; the alternative B
  keeps build 139's plain rows with a recorded `no-cell-copies` exclude for `src/domain/population/**`.
