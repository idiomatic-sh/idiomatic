# application/screen: re-review against REVIEW-CHECKLIST.md (bead ryo-fmx3.1.13.23.4.149, 29 Nov 2026)

Brief: `briefs/rereview.md`. I read REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md, checks/review-prechecks.md,
dataflow.md, leaks.md, gate-outcome.md and this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv and tests.tsv.
For code I read build 139 (`2a207464c`, read-only) for check_session.rs:838-910, :1155-1310, check_session/worker.rs:120-175,
pair_checks.rs:172-260 and pair_summary.rs:1755-1800.

**Scripts.** I ran them on a scratch copy of the contracts folder, twice: before the revision and after it. The scripts
were check-plain, check-types, check-quotes, check-graph, check-di, check-files, check-workorders, coverage,
tests-coverage, leaks, dataflow, decisions and check-ledger. After the revision none prints a line about this crate:
- check-plain 0;
- check-types: screen not named;
- check-quotes 1,667/0;
- check-graph 0;
- check-di: no screen line;
- check-files: no screen line;
- check-workorders: no screen line;
- coverage 13,719/0;
- leaks 0;
- dataflow: none of its 14 failures names screen;
- decisions: none about screen;
- check-ledger 305/0.

The other reviewers were editing at the same time, so the totals moved between runs. **Not run, per the brief:**
`checks/stub-workspace.py` and cargo. I judge A4, A5, B4, I5 and K3 from the last recorded result (stub-compile.md: 0
errors, 0 warnings; dataflow.md:482: the probe 0 errors, 0 warnings) and from my own reading. The reconcile pass re-runs
both against these revised lines.

## The checks

| # | Before | Rests on | Fix | After |
|---|---|---|---|---|
| A1 | PASS | api.txt: `# USE CASES`, `# PORTS`, `# FACTORIES (not a contract)`, then `# NO LONGER PUBLIC` | none | PASS |
| A2 | PASS | two use cases, one method each (`prepare_screens`, `screen`); public types are the ones their signatures reach | none | PASS |
| A3 | PASS | `ScreenFile` is declared here; this crate calls it and execute implements it | none | PASS |
| A4 | FAIL | sheet 5s item 2 and execute api.txt:49 need `Screens::symbols()` to make the worker's dictionary, but api.txt listed it private. The stub compile passed only because no stub calls it | `Screens::symbols` leaves the crate; `prepare_screens(&Programs, &BoundPrograms, ScreenTarget, &mut impl Intern)` interns the clause words into the worker's dictionary (decision 7 (b)) | PASS (reading; the stub compile is re-run at reconcile) |
| A5 | FAIL | `Screens::symbols` was private with the reason "no caller outside the crate needs it", which execute contradicts | as A4: the item is listed `-- REVIEW 29 Nov, not in the crate` with its reason | PASS |
| A6 | PASS | one `new()` per use-case struct; dataflow.dot shows only the edges (n3, n5, n13) building n207/n210 | none | PASS |
| A7 | PASS | brief DONE WHEN, first line: `listing-diff.py ryo_screen` | none | PASS |
| B1 | PASS | check-plain 0 | none | PASS |
| B2 | PASS | check-plain 0 (`&mut impl ryo_symbols::Intern` is a domain interface, not a primitive) | none | PASS |
| B3 | PASS, then FAIL | first run clean. Second run: "ryo_programs::LanguageNumber: named in application/execute, application/screen, defined by no listing", after the programs re-review dropped `LanguageNumber` | `ScreenLanguage.number` removed: `BoundPrograms` is already one language's | PASS (screen no longer named) |
| B4 | PASS | stub-compile.md 0/0; the new `ScreenPass` lists both variants | none | PASS (reading) |
| B5 | PASS | no mask, row, column or slot word in a signature (api.txt header lines 10-11) | none | PASS |
| C1 | PASS | the services hold nothing; `Programs`, `BoundPrograms` and the language data arrive per call | none | PASS |
| C2 | PASS | check-di prints no screen line | none | PASS |
| C3 | PASS | `screen` takes the file, its pass, its rules, the worker's scratch and the verdicts. `prepare_screens` now also takes the dictionary it interns into: an exception to PATTERN.md rule 3, which is decision 7 | decision 7 put to the owner | PASS, under decision 7 |
| C4 | PASS | no collaborators, so no environment trait | none | PASS |
| C5 | PASS | no `dyn` (`F: ScreenFile` is generic) | none | PASS |
| C6 | PASS | only the edges name `PrepareScreensUseCaseImpl` and `ScreenUseCaseImpl` (dataflow.dot builds edges) | none | PASS |
| C7 | PASS | `screen/fixtures/fake.rs`; tests.tsv rows in `screen/use_case_test.rs` drive the use case through the fake | none | PASS |
| D1 | PASS | tm-entries.md `nu-hex-screen` (nu-hex) and `crate-screen`; brief item 6: nu-hex 0.4.0, concept 0.2.1 | none | PASS |
| D2 | PASS | check-files prints no screen line | none | PASS (two new rows: `optimize/service.rs`, `tests/crossings.rs`) |
| D3 | FAIL | `optimize/` has `interface.rs` (moves row 99) and items, but no `service.rs` row | moves row: `optimize/service.rs`, `OptimizeService` runs the passes at build 139's call sites (pair_summary.rs:1768, :1775) | PASS |
| D4 | PASS | sheet 5x: each file within 400 lines; no catch-all name | none | PASS |
| D5 | PASS | check-graph 0; sheet IMPORTS (8) equals brief MAY IMPORT (8) | none | PASS |
| E1 | PASS | tm-violations.md V3, V17, V33, V52, V58, V79 all FIXED | none | PASS |
| E2 | PASS | tm-entries.md:89-91 `crate-screen`, `nu-hex-screen` and the allowlist at `crates/application/idiomatic-sh-ryo-screen` | none | PASS |
| E3 | PASS | `crate-executor` 105 replaced (tm-entries.md:248) | none | PASS |
| E4 | PASS | `no-cell-copies`, `static-domain-interfaces` and `test-only-features` are drafted with intent and globs (tm-entries.md 5c, 6a); `env-beside-struct` is not used (no Env) | the new `fixtures` feature must be added to `test-only-features` (needs other crates) | PASS |
| F1 | FAIL | sheet section 7: rows 19, 21 and 49 kept by "once per language per request set, shared by every worker", and "room for row 13", which M14 reverts | rows tagged: per worker, as build 139; row 13 not carried | PASS |
| F2 | FAIL | moves row 57 moved `Table.cells: FilledColumns` and the `WitnessTables` column storage (pair_checks.rs:172-178) into `ScreenScratch`: an owned cell list outside table and store. Row 64's `allowed` (:1062) is collected from a column | row 57: the cells are execute's store-table copy, lent by `facts` (M16), and the scratch keeps flags only; `Table.index` dropped (never read, :190); row 64: read by cursor | PASS |
| F3 | FAIL | tests.tsv had the allocation test only; no crossing-counter test (PATTERN.md section 8 layer 4 names "screen 6") | `screen_crossings_equal_the_cells_read`, `tests/crossings.rs` | PASS |
| F4 | FAIL | brief item 5 listed row 13 (the ten-worker wall cells) as an improvement it carries, and "once per language per request set, never per worker", against M14 | "none of its own": row 13 is a later perf iteration; the gate cells, the bar-cell rule and G1 +0.2% are kept; gate-outcome.md still names screen (needs other crates) | PASS |
| G1 | PASS | the lint images reach the screen through the SDK and name nothing here (sheet section 8) | none | PASS |
| G2 | PASS | the `CHECK_SESSION` names stay: execute times both passes | none | PASS |
| H1 | PASS | "Which of a file's programs can produce a row in that file, decided before they run." | none | PASS |
| H2 | PASS | rows 11, 28, 29 and 49 are inside the crate; the crossing halves (12, 21, 35) are named in section 7 | none | PASS |
| I1 | FAIL | check-workorders: brief.md:67 "at the gate: ..." is not a command. Also an open choice: M15's two `screen` calls had nothing to tell them apart, so the builder would have to invent it | two command lines; `ScreenPass { Contents, Checks }` on `screen` | PASS (script clean) |
| I2 | PASS | coverage.py 13,719 / 0 | none | PASS |
| I3 | FAIL | `screens_are_shared_by_workers` asserted the reverted sharing; no test held M15's two passes | renamed `screens_prepared_per_worker_answer_alike`; `prepare_builds_and_screen_builds_nothing`; new `the_contents_pass_reads_no_fact_and_its_skips_stand` | PASS |
| I4 | FAIL | the test-list line read `tests.tsv` by a relative path and treated the listing row as a test; the test run had no `--features fixtures` though tests/ use the fixture; the gate line was prose | absolute path, rows filtered by destination; `--features fixtures`, declared in the Cargo.toml row; commands with stated results | PASS |
| I5 | PASS | stub-compile.md: 0 errors, 0 warnings | none here | PASS by record; the reconcile pass re-runs it |
| J1 | PASS | check-quotes 0 failures | none | PASS |
| J2 | PASS | check-ledger 305 / 0 | none | PASS |
| J3 | FAIL | summary.md: "prepared once per language and shared", "One call per file", "Lint prepares the screens", `Screens::symbols` shown public, "9 items" private | summary revised, every changed line tagged; decision 7 added | PASS |
| K1 | PASS | dataflow.dot n203-n210: two use cases, the port, two impls and two factories; implements and builds edges as listed. The callers of `PrepareScreensUseCase` are lint's (n106, n124), where M14 puts execute | none here (needs other crates) | PASS (dataflow.py reads the revised listing with no screen failure) |
| K2 | PASS | dataflow.py 0 failures at the first run | none | PASS: the 14 failures now come from other crates' edits, none in screen |
| K3 | PASS | dataflow.md:482: the probe 0 errors, 0 warnings | none here | expected FAIL until `checks/dataflow_paths.py` follows `ScreenPass` and the new `prepare_screens` (needs other crates); not run, per the brief |
| L1 | PASS | leaks.py 0 | none | PASS |
| L2 | PASS | leaks.py 0 | none | PASS |
| L3 | PASS | tree reading by `Catalog::tree_reading` (moves rows 37, 46, 78; sheet 5L) | none | PASS |
| L4 | PASS | no pack or case read; check-graph 0 | none | PASS |

Before: 11 FAIL (A4, A5, D3, F1, F2, F3, F4, I1, I3, I4, J3). B3 also failed at the second run, after the programs
re-review dropped `LanguageNumber`, which makes 12. After: 0 FAIL in this crate's own files. K3 waits on the probe's paths, and A4, B4 and I5 on the reconcile stub compile.

## What changed (all tagged `[changed: REVIEW 29 Nov: <check>: ..]`)

- **api.txt**
  - `screen(.., ScreenPass, ..)`.
  - New `ScreenPass { Contents, Checks }`.
  - `prepare_screens(&Programs, &BoundPrograms, ScreenTarget, &mut impl ryo_symbols::Intern)`.
  - `Screens::symbols` and `ScreenLanguage.number` leave the crate.
  - `read_in_part` states what it answers at each pass, and `words` names the dictionary.
  - COUNT: 70 lines (31 USE CASES, 33 PORTS, 6 FACTORIES) and 13 private. The old COUNT and the brief's 32 PORTS were
    already off.
- **sheet.md**: section 5r (new) and decision 7 (new, open). Tags in section 5, 5t, the Surface paragraph, section 6
  (two new proof rows), section 7 (rows 19, 21, 49 and row 13) and section 9.
- **summary.md**
  - The page now says prepared per worker and two calls per file, with the new signatures.
  - Decision 7 added (open).
  - "Callers to update" lists the needs.
- **brief.md**
  - A REVIEW line, and the counts.
  - The F2 note.
  - PERF TO HOLD: per worker and two passes, with "none of its own".
  - DONE WHEN: `--features fixtures`, the test-list command and two gate commands.
  - DO NOT, and the DECIDED 9.3 and 9.4 lines marked withdrawn by MOVE.
- **moves.tsv**: rows 3 (feature `fixtures`), 10, 11, 19, 20, 22, 57, 64 and 88, plus two new rows (`optimize/service.rs`,
  `tests/crossings.rs`). 108 rows.
- **tests.tsv**: two rows renamed and two added (25 rows: 7 carried, 18 new).

## Needs other crates (for the reconcile pass; not edited here)

1. **application/execute**
   - Its `open` prepares the screens per worker (M14). `ScanEnv` gains a `PrepareScreensUseCase`. `ScanInputs` and
     `ScanLanguage` carry each language's `ScreenLanguage`, not a prepared `&Screens` (`ScanLanguage.screens`,
     `ScanInputs.unclaimed`).
   - Per language, after programs' `Bind::bind`, it lends `prepare_screens` that worker's `BoundPrograms` and dictionary.
     Build 139 keeps one `run` per shard job per language (check_session/worker.rs:137-152), but `ScanScratch::symbols` is
     one dictionary for every language.
   - It calls `screen` twice per file: `ScreenPass::Contents` before the fill, `ScreenPass::Checks` after it, with the same
     `rules`, `scratch` and `verdicts`.
   - In its `ScreenFile` view, `read_in_part` answers before the fill what build 139 knows then (`failed`,
     `unknown_permission`, recovery).
   - It enables screen's new `fixtures` feature as a dev-dependency to run `screen/fixtures/contract.rs`.
2. **inbound/lint**
   - `ScreensPort::prepare_screens` per run (dataflow.md rows 17 and 18; dataflow.dot n106, n116, n124) is replaced by
     execute's per-worker preparation.
   - Reconcile with M19, under which lint's session keeps `Screens`.
3. **checks/dataflow_paths.py** (the probe's source; a tool update, as T4 was)
   - `x_scan_body` calls `screen` twice, with `ScreenPass`.
   - `l4_screens` moves into the worker, after `Bind::bind`, with `&BoundPrograms` and the worker's dictionary.
   - `ScreenLanguage` has no `number`.
4. **gate-outcome.md**: row 13 ("frozen prepared set shared by every worker") still names screen. With M8 and M14 the
   screens are per worker, so screen should leave that row's crates, and the hono line's "`prepare_screens` once per
   language per request set" should go.
5. **tm-entries.md 6a** `test-only-features`: add `idiomatic-sh-ryo-screen/fixtures`.
6. **domain/programs**: keep `BoundPrograms::{plan, reads, crossings, emit}` and `Programs::cut`. The screen reads them in
   `prepare_screens`.
7. **PATTERN.md rule 3**: if the owner confirms decision 7, note the exception for interning at per-worker preparation. It
   covers programs' `Bind::bind`, operators' `prepare` (as programs' sheet cites it) and screen's `prepare_screens`.
8. **DECISIONS.md**: regenerate with `checks/decisions.py`. Screen 9.7 is open.

## Owner questions

- **Decision 7 (sheet section 10, summary).** How the screen's clause words reach the worker's dictionary.
  **Recommend (b):** `prepare_screens` interns them through a lent `&mut impl ryo_symbols::Intern`. That is build 139's
  `run.sym`, and the same shape as programs' re-reviewed `Bind::bind`. It needs one owner-approved exception to PATTERN.md
  rule 3 ("never a dictionary layer as an argument"), for the per-worker preparations. (a), a frozen
  `Screens::symbols()` that execute builds the dictionary from, no longer fits: the worker's `BoundPrograms` needs that
  dictionary first.
