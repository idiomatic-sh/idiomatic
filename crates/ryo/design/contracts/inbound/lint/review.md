# inbound/lint: re-review against REVIEW-CHECKLIST.md (bead ryo-fmx3.1.13.23.4.157, 29 Nov 2026)

Reviewer's brief: `briefs/rereview.md`. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md, checks/review-prechecks.md,
dataflow.md, leaks.md, gate-outcome.md, stub-compile.md, tm-entries.md, tm-violations.md, and this crate's api.txt, sheet.md,
summary.md, brief.md, moves.tsv, tests.tsv. Code read at 2a207464c (build 139) where a check rests on it.

Scripts run from the contracts folder, before and after the revision: check-plain, check-types, check-quotes, check-graph,
check-di, check-files, check-workorders, coverage, tests-coverage, leaks, dataflow, decisions, check-ledger. None printed a
line for inbound/lint before or after, except dataflow.py after (K2 below). The prechecks page names inbound/lint only as
the planted-fault example of check-workorders, not as a finding. Not run, as the brief says: stub-workspace.py and cargo.
A4, A5, B4, I5 and K3 are judged from the last stub-compile.md result (29 crates, 0 errors, 0 warnings) and dataflow.md's
status line (the composition probe 0 errors, 0 warnings), plus reading the new lines against the forms that compiled.

## The table

| check | before | fix | after |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS: api.txt `# USE CASES`, `# PORTS`, `# FACTORIES (not a contract)`, `# NO LONGER PUBLIC` in that order | none | PASS |
| A2 one trait, one method named like it | FAIL: api.txt:43-45 (before), `LintUseCase` had two methods, `lint` and `rows`; `rows` is not named like the use case. Tastemaker's `use-case-methods` lets an SDK-facing contract use case have several, but the checklist's read does not | `rows` is its own use case: `RowsUseCase::rows(&self, RunRequest)` (api.txt:47-48), `RowsUseCaseImpl<E>`, `RowsPorts<E> { lint, memory }`, `new`, its impls (api.txt:198-202); sheet 5b, 5c, 5j, 5t; moves rows for rows.rs, query run types, constants, three new rows; tests.tsv 4 rows to `rows/use_case_test.rs` | PASS: each use case has one method named for its directory; every other public type is reachable from them or from a port or factory signature |
| A3 ports declared by their user | PASS: Memory, Load, Screens, Population, Cache, Corpus and PathGlobs ports are lint's own (lint is their one user); `LanguagePort`, `SchedulerPort` are shared crates' (sheet 5, SURFACE note) | none | PASS |
| A4 an implementer has everything public | PASS: stub-compile.md, 0 errors; probe 0 errors (dataflow.md status) | new lines copy the `LintUseCaseImpl`/`LintPorts` forms that compile | PASS by reading; the reconcile's stub compile confirms |
| A5 the rest private with a reason | PASS: NO LONGER PUBLIC lines each carry `--` and a reason; adapters `pub(crate)` in their tags | none | PASS (same caveat as A4) |
| A6 one factory per adapter; only edges call | PASS: 7 adapters, 7 factories (`sysinfo`, `programs`, `screen`, `project`, `cache`, `corpus`, `globset`); lint calls none | none (`RowsUseCaseImpl::new` is a constructor, like `LintUseCaseImpl::new`) | PASS |
| A7 listing equals api.txt | PASS: brief DONE WHEN `cargo public-api .. listing-diff.py ryo_lint` | none | PASS |
| B1 no Option | PASS: check-plain prints nothing | none | PASS |
| B2 no bare primitives | PASS: check-plain prints nothing (`PathBuf`, `NonZeroU64` are std types the script accepts) | none | PASS |
| B3 one definition per concept | PASS: check-types, 0 defined twice | none | PASS |
| B4 enums list variants, structs fields | PASS: stub-compile.md | `RowsPorts` lists its two fields | PASS (reconcile compiles) |
| B5 no layout word | PASS by reading: no `Vec<u64>`, table, store, cursor or slot of storage in a signature; `RunReport.rows/columns`, `Finding.columns`, `HostRelation.rows`, `Slot` are the SDK user's report names | owner question 1 (sheet decision 9) | PASS by reading, open to the owner |
| C1 long-lived dependencies through `new` | FAIL: api.txt:45 (before) `rows(&self, RunRequest, &dyn MemoryPort)`: a port handed per call | the memory port is `RowsPorts.memory`, given to `RowsUseCaseImpl::new` (api.txt:198); decision 2's pick stands (only `query run` has a budget) | PASS |
| C2 no method takes or returns a store | PASS: check-di prints nothing for lint | sheet 5b step 6 and 5c rewritten to `scan.open(inputs, WorkerShare)` (the opener text was stale) | PASS |
| C3 methods take only what they act on | FAIL: same line as C1 | as C1: `rows(&self, RunRequest)` | PASS |
| C4 generics; one environment past three or another crate's service | PASS: `LintUseCaseImpl<E: LintEnv>` (form B), the rest `Arc<dyn ..Port>` | `RowsUseCaseImpl<E: LintEnv>` holds the lint use case and one `Arc<dyn MemoryPort>` | PASS |
| C5 `dyn` only at once-per-call or per-file crossings | PASS: sheet 9 How often | none | PASS |
| C6 only edges name concretes | PASS: factories generic over use-case traits; `ryo_store::Stores` named by edges only | stale "stores closure" comment fixed (api.txt imports) | PASS |
| C7 a fixture in a few lines; a fake-driven test | PASS: tests.tsv `use_case_test` rows over fakes; recording fakes per port | rows tests over a fake `MemoryPort` | PASS |
| D1 spec matches namespace | PASS: tm-entries.md `crate-lint`, `nu-hex-lint` | none | PASS |
| D2 primitive file names | PASS: check-files prints nothing for lint | new files `src/domain/{admit,route,decode}/{interface,service,service_test}.rs`, module files beside, `rows/{interface,use_case,types,use_case_test}.rs` | PASS: check-files prints nothing |
| D3 one trait in interface.rs, implemented in service.rs, no I/O in domain | FAIL: sheet 9 and api.txt header named `src/domain/{requests, reports, admission, decoding}`, which the 5t Files list did not hold; the crate's logic sat in one `lint/service.rs` with no interface | three private concepts `Admit`, `Route`, `Decode` (interface.rs + service.rs, no I/O); port calls stay in the use case's `lint/service.rs` (sheet 5t, 9; moves) | PASS |
| D4 file length; no catch-all | FAIL: moves rows 12-28 and 52 sent about 1,300 source lines to one `lint/service.rs`; `file-length` is 400 (tm-rules.md:488) | the body split across `domain/{admit,route,decode}/service.rs` and `lint/service.rs`, each told to stay at most 400 lines (brief MOVE, sheet 5t) | PASS |
| D5 imports; IMPORTS equals MAY IMPORT | PASS: check-graph | MAY IMPORT counted (15) | PASS |
| E1 no open tm-violations row | PASS: V24, V50 FIXED (tm-violations.md) | none | PASS |
| E2 entries exist at the new path | PASS: tm-entries.md:153-156 | none | PASS |
| E3 old-path rules re-pointed | PASS: `pipeline` 113 and `lint-allocation-test` 88 re-pointed (tm-entries.md:246, :249) | none | PASS |
| E4 new rules drafted | PASS: `no-cell-copies`, `static-domain-interfaces`, `env-beside-struct`, `test-only-features` all in tm-entries.md | none | PASS |
| F1 every live gain names a listing item | FAIL: sheet 7 row 13 "it never binds per worker" (M8 binds per worker at `open`), row 19 "prepare once per language per call" (M14: per worker), row 54 "`stores(active)`" (DI removed the opener) | rows 13, 19, 54 rewritten to M8, M14 and `scan.open(.., WorkerShare)`; 5b step 4 prepares screens per job | PASS |
| F2 hot data stays in the store | FAIL: sheet 5b step 6, 5e, 5s row 18, moves row 13 decode "answer tables" in the job with `Tables::read` and `Lookup::text` over the worker layer, the draft mechanism M1/M2 reverted | answers leave the job as the store's `S::Answers`, decoded after the jobs as build 139's `deliver` (`TableRead` cursors, `at` per cell, the rows' own words) | PASS in lint; needs table/store (below) |
| F3 allocation and crossing tests | PASS: tests.tsv `scan_allocations_do_not_grow_with_the_cell_count`, `findings_decode_with_no_owned_cell_copy`, tests/allocation.rs | none | PASS |
| F4 PERF TO HOLD complete | FAIL: brief item 5 lacked gate-outcome's "keys only when the cache keeps" (PG 10) and listed row 13 as carried though M8 defers it | all five improvements gate-outcome assigns, each with figure and cell; row 13 marked not built (OWED) | PASS |
| G1 benchmarks still build | PASS: sheet 8: the SDK's `Linter`, `print_measurement`, the `ryo::node_counters` event | `query run` row reads `RowsUseCase::rows` | PASS |
| G2 stderr keys and events produced | PASS: `CHECK_SESSION live` keys and the event kept (api.txt `print_measurement`) | 5s: clocks filled in every build (M18), was "under bench-hooks" | PASS |
| H1 Owns is one thing | PASS: "one lint call" | now "one run of rule requests over files, answered per request or as one table" | PASS |
| H2 each lever changeable here alone | PASS: sheet 7 aim-3 paragraph (admission, decoding, cache order, request-to-file map) | none | PASS |
| I1 no open choice; DONE WHEN commands | Script PASS; read FAIL: brief MOVE line "no SESSIONS, .. no on_owner", LEFT BEHIND "entry.rs:1-36 SESSIONS", DECIDED 17.4 "short private lock" and moves rows 10, 79 contradict DO NOT "(the thread-local session stays, M19)": two instructions, one builder's choice | every line says M19 (brief, moves rows 10, 79; DECIDED 17.4 marked withdrawn) | PASS (script prints nothing) |
| I2 moves cover the concept | PASS: coverage.py, 0 failures for lint | re-pointed destinations only | PASS |
| I3 tests carried or explained; port contracts | PASS: tests-coverage.py; a contract per port (memory's is the tip's, run by its adapter and fake rows) | rows tests moved; 210 rows, 160 in this crate | PASS |
| I4 DONE WHEN commands run as written | FAIL: `window-warm.py` with no arguments (it needs TAG TIP_IMAGES_DIR inside a window); `landing-gate.sh HEAD <tree> <images>` with no output stated; `cargo tree` "the 14 crates" (there are 15) | arguments, variables and expected output given; counts fixed | PASS |
| I5 contracts compile together | PASS: stub-compile.md | new lines in compiled forms | reconcile compiles (K3) |
| J1 quotes match | PASS: check-quotes 0 failures | no quote added | PASS |
| J2 ledger fates | PASS: check-ledger 0 failures | none | PASS |
| J3 summary matches the listing | FAIL: summary promise 5 "no thread-local session, no owner thread" (listing tag and M19 say the opposite), promise 2 "screens once per language" (M14), "exactly 14 crates" (15), stale line counts; sheet 5c described `LintParts` and a `stores` closure | summary and sheet 5c rewritten to the listing | PASS |
| K1 dataflow nodes match the listing | PASS: dataflow.dot from the listings | regenerated by dataflow.py: `RowsUseCase` and `RowsPorts`' edges appear | PASS |
| K2 dataflow.py passes | PASS (0 failures at HEAD) | none here | FAIL until reconcile: `path a step 12: LintUseCase::rows is on no listing` (checks/dataflow_paths.py, not this crate's file); the other 13 failures it prints now are other crates' edits in flight |
| K3 composition probe type-checks | PASS (dataflow.md status) | none here | FAIL until reconcile: the probe body calls `lint.rows(request, &memory)` (dataflow_paths.py:325-333) |
| L1 no language concept | PASS: leaks.py, nothing for lint | none | PASS |
| L2 no linter or rule concept | PASS: leaks.py | none | PASS |
| L3 relations declared by languages | PASS: lint names no relation or kind | none | PASS |
| L4 benchmark packs not read | PASS: leaks.py, check-graph | none | PASS |

Fails before: 11 (A2, C1, C3, D3, D4, F1, F2, F4, I1 by read, I4, J3). Stale text was also fixed under C2 and G2, which passed.
Fails after: K2 and K3, both waiting on `checks/dataflow_paths.py` (below); every other check passes.

## Needs other crates (for the reconcile pass)

1. **checks/dataflow_paths.py (path a, the command line's `query run`)**: replace step 12 `LintUseCase::rows` with
   `RowsUseCaseImpl::new(RowsPorts { lint, memory: Arc::new(sysinfo(budget)) })` then `RowsUseCase::rows(RunRequest)`; the
   probe body (lines 325-333) the same. Path a/b's `l4_screens` runs inside each job (M14). This clears K2 and K3.
2. **edges/sdk**: `query::run` composes `RowsUseCaseImpl` per call, holds `Box<dyn RowsUseCase>` and calls
   `rows(request)`; the SDK re-exports `RowsUseCase` only if its own listing needs it (it does not today). `Linter` is
   unchanged.
3. **edges/cli**: `query run` composes `RowsUseCaseImpl` the same way (cli sheet 5; dataflow path a rows 10-12).
4. **application/execute**: `ScanWorkers::open`'s MOVE tag says it "prepares its screens .. once per worker", while
   `ScanInputs.languages[n].screens` and `ScanInputs.unclaimed` take `&Screens` from the caller. Lint now prepares them
   through `ScreensPort` once per language per job and hands them in (build 139's per-shard `Retained`, M14); execute's
   `open` should only bind their clause words into the worker's dictionary (M12). If execute prepares them instead, lint's
   `ScreensPort` and `ScanInputs`' screens fields go together; one owner either way.
5. **domain/table and outbound/store**: `Tables::Answers: TableRead + Send + Sync` lends no word lookup, so lint cannot turn
   a Symbol cell of an answer row into text as build 139's `Row::decode` does through the answer `Words` (M2). Add
   `ryo_symbols::Lookup` to the `Answers` bound (store: `impl Lookup for AnswerRows`), or a listed method that lends it.
6. **gate-outcome.md**: "frozen prepared set shared by every worker" (PG 13) names lint among its crates as an
   improvement of this build; mechanisms.md M8 and M14 make it the first later perf iteration. Its ten-worker cells should
   read OWED by design, or the row should say "later iteration", so no builder is asked to carry it.
7. **tm-entries.md** (nothing required): `RowsUseCaseImpl<E>` holds a `LintUseCaseImpl<E>` field; the generic form of
   `use-case-ports` (tm-entries.md section 4) admits it as it admits `scan: E::Scan`. If the reconcile keeps the 0.1.3 form,
   both fields are findings alike.

## Owner questions

1. **B5, report words** (sheet decision 9, summary "Open"): `RunReport.rows/columns`, `Finding.columns`,
   `HostRelation.rows` and `Slot` are the SDK's user-facing names, not storage layout. Recommend: keep them; read B5 as the
   storage-layout rule.
