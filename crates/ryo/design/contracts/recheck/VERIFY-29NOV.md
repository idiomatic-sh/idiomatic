# Verify 29 Nov: the "After shared fixes 29 Nov" rows, re-checked independently

Read-only pass over the 23 recheck files. For each row: the line's wording in REVIEW-CHECKLIST.md, the cited file:line opened, and a
call made on whether the line now holds for that crate. 43 rows: 42 agree, 1 disagree.

## Scripts (run from the contracts folder)

Every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py` and `profiling.py static` exit 0 with no failure line:
check-di, check-files, check-workorders print nothing; check-graph 22 sheets 0 failures; check-ledger 305 declarations 0 failures;
check-plain 0 lines; check-quotes 1684 quotes 0 failures; check-types 914 types 0 defined twice; leaks 0 leaks (12 allowlist rows);
dataflow 354 nodes 0 failures; coverage 13719 tip files 0 failures; profiling.py static prints nothing.

## Rows

| Crate | Line | Verdict | Why |
|---|---|---|---|
| application/execute | E2 | agree | tm-entries.md:101 execute's allowlist now has measure; it also covers every IMPORTS crate in the sheet |
| application/execute | K1 | agree | dataflow_paths.py:25 lists `ScreeningPassService::new`; dataflow.dot:78 node n47 has 3 `builds` edges in, from n15 `ryo_cli::resources::run`, n3 `Linter::new` and n5 `query::run` |
| application/execute | N31 | agree | lint api.txt:227, sheet.md:453, :620, brief.md:61 print the whole build-139 `CHECK_SESSION live` key list. execute api.txt:77-78 (`open_counters`, `OpenCounters`) and :94-95 (`ScanCounters` `distinct_pairs`, `literal_positions`, `visit_projects`; `ScanClocks.bound_proofs`) carry them. The test is at lint tests.tsv:213 |
| application/project | E2 | agree | tm-entries.md:109 (the cross_file package) has measure, and every IMPORTS crate is there |
| application/project | K1 | agree | dataflow_paths.py:26 `SpreadService::new`; dataflow.dot:91 n26 has the 3 `builds` edges |
| application/project | G2 | agree | project api.txt:90 `CrossFileAnswers.workers_cpu`; lint prints `project=` as cross_file time plus `workers_cpu` (api.txt:227, sheet.md:453, brief.md:61) |
| application/project | N31 | agree | same evidence as G2; `visit_projects` goes through execute's `ScanCounters` |
| application/screen | E2 | agree | tm-entries.md:93 has measure; the allowlist equals the sheet's IMPORTS |
| application/screen | K1 | agree | dataflow_paths.py:22-24; dataflow.dot:57, :60, :63 (n296, n299, n302) each have the 3 `builds` edges |
| application/screen | N31 | agree | screen api.txt:60-61 (`literal_positions`, `requirement_programs`) go through execute into the line lint prints (lint api.txt:227) |
| benchmarks | E2 | agree | tm-entries.md:598 (lint_images allowlist gains measure and profile-tools), :599 (new profile_tools allowlist: measure), :606 `crate-profile-tools`. The allocator is in measure proper (measure api.txt:232). Small drift: tm-entries.md:665 and :682 name it `ryo_measure::allocation::service::CountingAllocator`, but the listing path is `allocations::counting_allocator::value` |
| domain/measure | K1 | agree | dataflow_paths.py:16-17; dataflow.dot:307 n175 `Kit::all_off` and :114 n286 `thread_cpu` each have the 3 `builds` edges |
| domain/operators | K1 | agree | dataflow_paths.py:18-19; dataflow.dot:374 n201 `KernelsService::new`, :391 n218 `StopsService::new`, each with the 3 `builds` edges |
| domain/plan | K1 | agree | dataflow_paths.py:20-21; dataflow.dot:416 n228 `PassesService::new`, :413 n225 `PartitionService::new`, each with the 3 `builds` edges |
| domain/programs | (none) | agree | profiling.md:258 P24 `prog` = `n`; benchmarks/sheet.md section 8 (:497 onward) has the per-rule times of ryoql, plan and programs; REVIEW-CHECKLIST.md:68 G1 cites section 5 (e) and section 8 |
| domain/relations | N7 | agree | profiling.md:242 `rel` = `n`; the note after :276 (settlement 2: no kit, no point; callers measure). relations api.txt has no Point and no Instruments; O7 (:391) is annotated. The line holds vacuously: the crate has no points |
| domain/relations | N8 | agree | profiling.md:243 `rel` = `n`; same reason |
| domain/relations | N9 | agree | profiling.md:244 `rel` = `n`; same reason |
| domain/relations | N34 | agree | profiling.md:269 `rel` = `n`; the callers time `declared_terms` and `words_of` at their own points (profiling-beads/10-execute.md:40, 12-language.md:48-49). `relation_named` is per name (rule 3) |
| domain/ryoql | (none) | agree | benchmarks/sheet.md section 8 has the N37 item |
| domain/symbols | (none) | agree | the points `execute.open.seeded`, `language.open.layer`, `execute.scan.clear`, `language.walk.clear`, `cross_file.share`, `execute.share.freeze` and `language.vocabulary.freeze` are in profiling-beads 10/11/12 and in the briefs and listings of execute, project and language. REVIEW-CHECKLIST.md:185 states N57 as the rule |
| domain/table | N7 | agree | profiling.md:242 `tab` = `n`, with its note (no kit; the calls are timed at `StorePoint`). table api.txt has no Point or Instruments |
| domain/table | N8 | agree | profiling.md:243 `tab` = `n` |
| domain/table | N9 | agree | profiling.md:244 `tab` = `n` |
| domain/table | N34 | agree | profiling.md:269 `tab` = `n` |
| domain/tree | D4 | agree | brief.md:57, :69-70, :76 forbid any ignore and add a find over 400 lines and a git grep for ignore lines to DONE WHEN. api.txt:59, :78-84, :131-137 split out `TreeText`. Summing the moves.tsv ranges makes the files plausible under 400 lines once the doc lines are taken out (tree_write/interface.rs gets about 240 doc lines, tree_read/interface.rs about 300). No catch-all names. Two leftovers: brief.md:56 item 6 still says the tree allowlist is `["idiomatic-sh-ryo-table"]`, but tm-entries.md:35 adds measure. moves.tsv:18-19 still quote the old `// ignore:` text in their REVIEW tag; the later RECHECK-SHARED tag on the same line overrides it |
| domain/tree | N49 | agree | api.txt:272-274 `LocateService<I>`, `impl<I: Instruments> Locate`, `new(I)`; :256-260 `TreePoint` and its `From`; :281 `Default` under NO LONGER PUBLIC. The sheet IMPORTS (:374) is `table, measure`; brief.md:38 and :94; tests.tsv:25. The probe and stubs use `LocateService::new(kit())` (dataflow_paths.py:400-402; stub-workspace.py:1069-1070). dataflow.dot:338 has the 3 `builds` edges |
| edges/cli | E2 | agree | tm-entries.md:196 has tree and measure, and covers every IMPORTS crate (with the nine languages) |
| edges/sdk | E2 | agree | tm-entries.md:186 has tree and measure, and covers every IMPORTS crate |
| inbound/lint | E1 | **disagree** | V50 is FIXED (tm-violations.md:130). But section 3's inbound/lint row at tm-violations.md:196 still reads "missing; RE-POINT 88, 113", and it is not annotated. The work is done (tm-entries.md:155-156 `crate-lint`/`nu-hex-lint`, :158 pipeline, :248 lint-allocation-test). That is the same stale-row case the editor annotated for cache (:193), store (:192) and language (:191), so an open-looking row is left for this crate |
| inbound/lint | E2 | agree | tm-entries.md:157 has measure, and covers every IMPORTS crate |
| inbound/validate | E2 | agree | tm-entries.md:166 has measure |
| languages | A7 | agree | languages/api.txt:73-101 hold only the kit-taking `fixtures::walk<I>(I)` (9) and python `contracts::*<I>(I)` (5). The old forms are under NO LONGER PUBLIC (:125-138, :149-150), and the template lines :121-122 are now comments. The probe calls `walk(kit())`, `pip(kit())` (dataflow_paths.py:428). The derive rule is at REVIEW-CHECKLIST.md:18 |
| outbound/cache | E1 | agree | tm-violations.md:193 annotated present (tm-entries.md:131-133) |
| outbound/cache | E2 | agree | tm-entries.md:133 `allowed-packages = ["idiomatic-sh-ryo-measure"]` |
| outbound/cache | N52 | agree (weak) | brief.md:89 and sheet.md:664 give the one-line reason: `Records` calls are per key, record or scope, so per row. That fits PATTERN.md section 9 rule 5. But profiling-beads/14-cache.md:29 keeps "lint call / point" in its crossed and decision columns, which contradicts its own annotation. And sheet.md:403 still plans a "second backend = a compressed record format", a sign the part is worth swapping |
| outbound/corpus | E2 | agree | tm-entries.md:141 has language and measure |
| outbound/language | E1 | agree | tm-violations.md:191 annotated done (tm-entries.md:115-117) |
| outbound/language | E2 | agree | tm-entries.md:117 has measure and every IMPORTS crate |
| outbound/scheduler | E2 | agree | tm-entries.md:149 has measure |
| outbound/store | E1 | agree | tm-violations.md:192 annotated present (tm-entries.md:123-125, the concept binding on ryo_table at :124) |
| outbound/store | E2 | agree | tm-entries.md:125 has table and measure. Drift: outbound/store/summary.md:94 still says the allowlist is "`idiomatic-sh-ryo-table` only" |
| outbound/store | N52 | agree | api.txt:100-103 `ColumnPool` (`take`, `give`), :165-169 `ColumnPoolService`, `Stores::new(P, I)`; brief.md:87 (NOT MEASURED, per column) and :89 (SWAPPABLE PARTS); profiling-beads/13-store.md:46 tagged superseded; stubs use `Stores<Pool, Kit>` (stub-workspace.py:1011); dataflow.dot:132 n319 has the 3 `builds` edges |

## Grep: exemptions in the crate folders

No `allow(`, `#[ignore]`, `tastemaker: ignore` or `tm: ignore` line is drafted. Every "no exemption" hit is the owner's rule quoted.
Option texts that offered an exemption (operators summary.md:180, language sheet.md:762, summary.md:276, project summary.md:144) are
each followed by an accepted decision with no exemption. One to look at:

- outbound/store/summary.md:94: "`no-cell-copies` exempts this crate, which owns the cells". The entry is tm-entries.md:390, whose
  exclude list has `crates/domain/idiomatic-sh-ryo-table/**`, `crates/outbound/idiomatic-sh-ryo-store/**` and the test and fixture
  paths. It is a scope exclusion in a shared file, not in a crate folder, but under "no exemptions, ever" the owner should rule on it.

## Grep: leftover `Profile`, `Ledger`, `MeterOff`, `Timed<`, `metered`

105 hits outside lines tagged superseded or dropped. Most are not leftovers:
- `*_metered` images and the lint_images `metered` feature: the live O6 design (profiling.md:67-69).
- history inside `[changed: ..]` tags.
- `MeterOff` only in RECHECK notes recording its removal (cli sheet.md:548, sdk sheet.md:553).
- `Timed<` only in measure api.txt:285 (the withdrawn-design note).
- `Ledger` only as "Ledger fates" section titles.

These live, untagged text lines still present the withdrawn step ledger (`Profile`, `ProfileService`, removed by PROFILING 29 Nov O2) as current:

| File:line | Leftover |
|---|---|
| edges/cli/moves.tsv:191 | work-order row says "CliLoad (Profile = ProfileService)" and "`LoadService::new(parse, lower, ProfileService::new())`"; no later tag on the row |
| edges/cli/sheet.md:375 | prose: "programs' `LoadService::new(E::Parse, E::Lower, E::Profile)`" |
| domain/programs/api.txt:31 | header comment: "`LoadEnv` holds `Profile`" |
| domain/operators/api.txt:31 | header comment: "the `Profile` ledger sits in USE CASES and `ProfileService` .. in FACTORIES" |
| domain/programs/moves.tsv:17 | REVIEW tag "Profile::query per rule", no later tag on the row (row 16 has one, row 17 does not) |
