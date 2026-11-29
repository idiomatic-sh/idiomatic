# RECHECK 29 Nov: domain/ryoql

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Bead ryo-fmx3.1.13.23.4.166.6 (locked spec profiling-beads/6-ryoql.md); epic ryo-fmx3.1.13.23.4. Judged fresh against
REVIEW-CHECKLIST.md A-N. Paths are relative to `domain/ryoql/` unless named. Line numbers are after the fixes below.

Scripts run from the contracts folder, 29 Nov: check-plain, check-types, check-di, check-files, check-graph, check-workorders,
check-quotes, check-ledger, leaks, dataflow, coverage, `profiling.py static domain/ryoql`: nothing printed for the crate
(before and after the fixes). Stub workspace (`stub-workspace.py` into a scratch dir, `RUSTFLAGS='-D warnings' cargo check` of all
31 packages with the probe, `--all-targets --offline`): 0 errors, 0 warnings.

"pages": the line's script reads a built crate or a run (`profiling.py outputs`, `gate-compare.py`, `price-root-split.py`, G5
`nm`); judged PASS when the work order carries the command with its bar and nothing on the pages stops the measure.

| # | Result | Decided by |
|---|---|---|
| A1 | PASS | api.txt:61 USE CASES, :257 PORTS, :267 FACTORIES, :287 NO LONGER PUBLIC |
| A2 | PASS | `Parse` (parse/, two methods) and `Check` (check/, three) with their contracts (pick 3; brief.md:2); the rest reachable |
| A3 | PASS | api.txt:258-265 `Syntax` declared here, used by `ParseService` and `CheckService` |
| A4 | PASS | stub compile 0/0; `syntax/fixtures.rs` implements the port |
| A5 | PASS | api.txt:287 on, each with its reason |
| A6 | PASS | api.txt:269, 272, 275 one `new` per service; dataflow.dot:1134-1136 built only by edges |
| A7 | PASS | brief.md:89 listing-diff |
| B1 | PASS | check-plain.py |
| B2 | PASS | check-plain.py |
| B3 | PASS | check-types.py |
| B4 | PASS | stub compile 0/0; sheet 5w variants listed |
| B5 | PASS | no rows/columns/slots in a signature (sheet section 9, api.txt types are text and program vocabulary) |
| C1 | PASS (fixed) | api.txt:269, 272, 275; brief.md:39-53 now names the kit in all three services |
| C2 | PASS | check-di.py |
| C3 | PASS | `Parse::modules(&QueryModuleCatalog)`, `Parse::rules`, `Check::check(QueryRequest)` take what they act on |
| C4 | PASS | api.txt:277-285 `SyntaxEnv`, `CheckEnv` (form B); `ParseService<S, I>` form A (two collaborators, none another crate's service) |
| C5 | PASS | no `dyn` on the listing; brief.md:99 DO NOT |
| C6 | PASS | `SyntaxService` named only in compositions (dataflow.dot builds); V67 FIXED (no factory re-export) |
| C7 | PASS | tests.tsv:41 `check_through_fixtures`, :42 `parse_through_fixture` |
| D1 | PASS | tm-entries.md:66 `domain-ryoql` = `idiomatic.arch/domain` |
| D2 | PASS | check-files.py |
| D3 | PASS | sheet 5t tree: each concept interface.rs + service.rs; domain, no I/O |
| D4 | PASS | sheet 5t: pick 2 splits the oversized files; no catch-all names |
| D5 | PASS | check-graph.py; sheet.md:595 = brief.md:54 + measure |
| E1 | PASS | tm-violations.md V8, V21, V37, V38, V67, V68, V74, V82 FIXED |
| E2 | PASS | tm-entries.md:65-66 `crate-ryoql`, `domain-ryoql` at the new path |
| E3 | PASS | tm-entries.md:242 `grammar-lists-every-parser` (line 73) and :243 `relation-columns-by-name` (line 74) re-pointed |
| E4 | PASS | sheet.md:486 `lint-path-never-checks` drafted (intent, globs, planted fault), placed tm-entries.md:611; brief.md:83-87 names the others |
| F1 | PASS | sheet section 7: rows 8, 40 (crate column) and 1, 45, 13 each name a listing item (brief.md:69-74) |
| F2 | PASS | no cell data in the crate |
| F3 | PASS | brief.md:67-68: no call per file, row or cell, so no allocation or crossing test |
| F4 | PASS | brief.md:75-82: gate cells, bar-cell rule (nf139), G1 +0.2%, row 8 held at build 139 (= gate-outcome.md:449) |
| G1 | PASS | sheet section 8 (start-up images, validate, `query run`) |
| G2 | PASS | no stderr key or tracing event of its own (sheet section 8) |
| H1 | PASS | sheet.md:10 "reading RyoQL" |
| H2 | PASS | L6 (levers.md:51 ONE-CRATE, the winnow adapter); L3 is programs' |
| I1 | PASS (fixed) | check-workorders.py; brief.md:15-17 and :47-53 no longer state the pre-pick-2 layout or "the owner's, build to this until it is answered" |
| I2 | PASS (fixed) | coverage.py; brief.md:10 counts now the file's (268 rows) |
| I3 | PASS (fixed) | tests.tsv:3-10 destinations are the front concepts' own service_test.rs (pick 2, moves.tsv); brief.md:58 counts |
| I4 | PASS (fixed) | brief.md:96 loop with values; :97 images.sh + window-nine.sh list form + window-table.py |
| I5 | PASS | stub workspace 0/0 |
| J1 | PASS | check-quotes.py |
| J2 | PASS | check-ledger.py |
| J3 | PASS (fixed) | summary.md FACTORIES with the kit and `ParseService<S, I>`; "How it is measured" names `ParseService::new` |
| K1 | PASS | dataflow.dot (regenerated by dataflow.py after the fixes): nodes `Check`, `CheckEnv`, `CheckService`, `CheckService::new`, `Parse`, `ParseService`, `ParseService::new`, `Syntax` (port), `SyntaxEnv`, `SyntaxService`, `SyntaxService::new`; each service `implements` its trait; `SyntaxEnv` calls operators' catalog and `Instruments`, `CheckEnv` calls `Syntax`, relations' catalog and `Instruments`, `ParseService` calls `Syntax` and `Instruments`; each `new` builds its service and is built by the cli and sdk entries (`_LINT_PARTS`, `_VALIDATE_PARTS`) |
| K2 | PASS | dataflow.py |
| K3 | PASS | probe in the stub check, 0/0 |
| L1 | PASS | leaks.py |
| L2 | PASS | leaks.py |
| L3 | PASS | leaks.py; relations through `CheckEnv::Catalog` |
| L4 | PASS | leaks.py, check-graph.py |
| M1 | PASS | relations come from `ryo_relations::Catalog` (api.txt:281): a new family is catalog data |
| M2 | PASS | the front checks read the catalog, not the parser |
| M3 | PASS | no per-file assumption: crossed per request |
| M4 | PASS | no phase order in the contract |
| M5 | PASS | the written program keeps every field (api.txt:61-240, REVIEW 29 Nov B4) |
| N1 | PASS (pages) | brief.md:114-115 |
| N2 | PASS (pages) | brief.md:114-115 |
| N3 | PASS | n: OWNS P38 only (brief.md:107) |
| N4 | PASS | n |
| N5 | PASS | n |
| N6 | PASS (pages) | brief.md:114-115 |
| N7 | PASS (pages) | brief.md:101-102 |
| N8 | PASS (pages) | brief.md:101-102 |
| N9 | PASS (pages) | brief.md:101-102 |
| N10 | PASS | n |
| N11 | PASS (pages) | brief.md:114-115 |
| N12 | PASS (fixed) | brief.md:96 PRICE_BY_CRATE over the five workloads |
| N13 | PASS (pages) | brief.md:114-115 |
| N14 | PASS (pages) | brief.md:114-115 |
| N15 | PASS (pages) | brief.md:114-115 |
| N16 | PASS (pages) | brief.md:114-115 |
| N17 | PASS (pages) | brief.md:114-115 |
| N18 | PASS (pages) | brief.md:114-115 |
| N19 | PASS (pages) | brief.md:114-115 |
| N20 | PASS (pages) | brief.md:114-115 |
| N21 | PASS (pages) | brief.md:114-115 |
| N22 | PASS | n: not per file (brief.md:67-68) |
| N23 | PASS | n: touches no cell |
| N24 | PASS | n |
| N25 | PASS (pages) | brief.md:113-114 |
| N26 | PASS (pages) | brief.md:113-114 |
| N27 | PASS (pages) | brief.md:113-114 |
| N28 | PASS (pages) | domain: 0 |
| N29 | PASS (pages) | no I/O: 0 |
| N30 | PASS | n |
| N31 | PASS | n |
| N32 | PASS | n |
| N33 | PASS | makes no rows; `ryoql.parse.*` count texts in/out (locked spec rows 2-3) |
| N34 | PASS | a refusal shows as rows in less rows out at `ryoql.parse.rules`; check's refusal leaves its point (locked spec Done when) |
| N35 | PASS | brief.md:108 N and 4N, three measures |
| N36 | PASS | brief.md:108 `parse`, `check`, `syntax` through public `new` with `Kit::all_off()` |
| N37 | PASS | brief.md:107 OWNS P38; benchmarks/moves.tsv:428-432 `verify_cases` moved path-only (see shared change in recheck/domain-programs.md) |
| N38 | PASS (pages) | brief.md:114-115 |
| N39 | PASS (pages) | brief.md:114-115 |
| N40 | PASS (pages) | brief.md:101-102 points drive the slot |
| N41 | PASS (pages) | brief.md:101-102 points drive the slot |
| N42 | PASS | tests.tsv:46 `ryoql_enters_every_point`; profiling.py static |
| N43 | PASS (pages) | brief.md:101-102 points drive the slot |
| N44 | PASS (pages) | brief.md:101-102 points drive the slot |
| N45 | PASS (pages) | brief.md:101-102 points drive the slot |
| N46 | PASS (pages) | brief.md:101-102 points drive the slot |
| N47 | PASS (pages) | brief.md:101-102 points drive the slot |
| N48 | PASS | no run counter read; brief.md:111 DO NOT |
| N49 | PASS (fixed) | api.txt:269, 272, 275, 284-285; brief.md:101 now lists `ParseService::new`; sheet 5t and PROFILING section |
| N50 | PASS | api.txt:242-255 `RyoqlPoint` in parse/types.rs and its `From` |
| N51 | PASS | brief.md:103-105 two per-token places |
| N52 | PASS | brief.md:106 = profiling-beads/6-ryoql.md row 1 (`Syntax`); see note |
| N53 | PASS | brief.md:111; profiling.py static |
| N54 | PASS (pages) | brief.md:101 `GateKit`; G1 brief.md:96 |
| N55 | PASS | brief.md:109 none |
| N56 | PASS | brief.md:100-115 |
| N57 | PASS | sheet.md:595, brief.md:54, :110 |
| N58 | PASS | none on the listing (profiling.py static) |
| N59 | PASS (pages) | brief.md:115 |

**Crate: PASS** (every line PASS after the fixes below).

Note (not a FAIL, for whoever reopens the locked spec): pick 2 made the eight front modules crate-private concepts with their own
`<Dir>Service`, which `CheckService` builds privately. PATTERN.md 9.5 lists "a set of checks" among parts injected through `new`;
the locked spec (rows 25-27) chose points (`ryoql.check.link`, `.inputs`, `.validate`) for them instead, so N52 passes against it.

## Fixes made (each tagged `[changed: RECHECK 29 Nov: <line>: ..]`)
- brief.md:10 (I2): move counts from the file.
- brief.md:39-41 (I4): listing line counts recounted after PROFILING (210: 189, 5, 16), was 196.
- brief.md:15-17 (I1): the front modules go to their own concepts (pick 2), was "private functions of CheckService".
- brief.md:47-53 (I1, C1, N49): files as sheet 5t after pick 2; services with `SyntaxEnv::Instruments`, `CheckEnv::Instruments`,
  `ParseService<S, I>`; the "owner's question .. build to this" removed (decided).
- brief.md:58-61 (I3): test counts from the file.
- brief.md:96 (I4, N12): PRICE_BY_CRATE loop with values, was `<project>` and prose.
- brief.md:97 (I4): start-up gate with values (images.sh, window-nine.sh list form, window-table.py), was `<tag> <spec> <rev>`.
- brief.md:101 (N49, N56): TAKES INSTRUMENTS + `ParseService::new`.
- tests.tsv:3-10 (I3): destinations `src/<front module>/service_test.rs`, was `src/check/service_test.rs`.
- summary.md FACTORIES and "How it is measured" (J3): the kit, `ParseService<S, I>`, `RyoqlPoint`.
- sheet.md 5t `parse/service.rs` line and PROFILING section (N49): `ParseService<S, I>`, `ParseService::new` takes the kit.

## Shared-file changes needed (not edited)
None of its own. (N37's benchmarks sheet line is the one in recheck/domain-programs.md, shared change 2.)


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| (none) | PASS | no line was FAIL; its one shared item (benchmarks sheet section 8 for N37) is made (benchmarks/sheet.md section 8) |
