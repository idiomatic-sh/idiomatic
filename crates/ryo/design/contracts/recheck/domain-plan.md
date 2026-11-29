# RECHECK 29 Nov: domain/plan

[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

Bead ryo-fmx3.1.13.23.4.166.7 (locked spec profiling-beads/7-plan.md); epic ryo-fmx3.1.13.23.4. Judged fresh against
REVIEW-CHECKLIST.md A-N. Paths are relative to `domain/plan/` unless named. Line numbers are after the fixes below.

Scripts run from the contracts folder, 29 Nov: check-plain, check-types, check-di, check-files, check-graph, check-workorders,
check-quotes, check-ledger, leaks, dataflow, coverage, `profiling.py static domain/plan`: nothing printed for the crate (before
and after the fixes). Stub workspace (`stub-workspace.py` into a scratch dir, `RUSTFLAGS='-D warnings' cargo check` of all 31
packages with the probe, `--all-targets --offline`): 0 errors, 0 warnings. (`dataflow.py` rewrites dataflow.dot/.md/.mmd from
the listings each run; the node numbers below are from the run after the fixes.)

"pages": the line's script reads a built crate or a run (`profiling.py outputs`, `gate-compare.py`, `price-root-split.py`, G5
`nm`); judged PASS when the work order carries the command with its bar and nothing on the pages stops the measure.

| # | Result | Decided by |
|---|---|---|
| A1 | PASS | api.txt:44 USE CASES, :183 PORTS, :186 FACTORIES, :207 NO LONGER PUBLIC |
| A2 | PASS | `Lower` (lower/, `lower`, `logical`, `judge`, api.txt:45-48); `Passes`, `Partition` named for their dirs (api.txt:162-165) |
| A3 | PASS | no port (api.txt:183-185) |
| A4 | PASS | stub compile 0/0; `Steps`, `PartitionedRule` public so the two seams can be implemented outside (api.txt:166-167) |
| A5 | PASS | api.txt:207 on, with reasons |
| A6 | PASS | api.txt:189, 201, 204 one `new` per service |
| A7 | PASS | brief.md:93 listing-diff |
| B1 | PASS | check-plain.py |
| B2 | PASS | check-plain.py |
| B3 | PASS | check-types.py |
| B4 | PASS | stub compile 0/0 |
| B5 | PASS | `CrossingBound` (api.txt:74, was `CrossingRows`), `ContextEntry` (5t, was rows): layout words removed |
| C1 | PASS (fixed) | api.txt:189; brief.md:36-42 now injects the passes, the cut and the kit |
| C2 | PASS | check-di.py |
| C3 | PASS | `lower(LowerRequest)`, `logical(&Plan, &[RuleOrdinal], then)`, `judge(&CheckedQuery, ..)` take what they act on |
| C4 | PASS | api.txt:191-199 `LowerEnv` (form B, six members); `PassesService<I>`, `PartitionService<I>` form A |
| C5 | PASS | no `dyn`; brief.md:105 DO NOT |
| C6 | PASS | services named only by the edges' compositions |
| C7 | PASS (fixed) | tests.tsv:95 `lower_through_fakes` (six collaborators), :99 `passes_that_mark_nothing_keep_findings`, :100 `fixture_partition_is_carried` |
| D1 | PASS | tm-entries.md:74 `domain-plan` = `idiomatic.arch/domain` |
| D2 | PASS (fixed) | check-files.py; sheet 5t now lists `expansion/steps/` and `partition/partitioned_rule/` at the listing's paths |
| D3 | PASS | sheet 5t: each concept interface.rs + service.rs; no I/O |
| D4 | PASS | sheet 5t: no catch-all names |
| D5 | PASS | check-graph.py; sheet.md:657 = brief.md:52 + measure |
| E1 | PASS | tm-violations.md V5, V19, V36, V44, V73, V76 FIXED |
| E2 | PASS | tm-entries.md:73-74 |
| E3 | PASS | tm-entries.md:239 `fact-reads-through-lookup` (line 70), :243 `relation-columns-by-name` (line 74) re-pointed |
| E4 | PASS | brief.md:90-92 names `static-domain-interfaces`, `env-beside-struct`, `no-cell-copies` (all drafted, tm-entries.md 5c, 5d, 6a) |
| F1 | PASS | brief.md:67-71: rows 1, 7, 8, 16, 20, 23, 35, 40 each kept by a listing item (sheet section 7); 27, 46 lost; 53 parked |
| F2 | PASS | load-time data only (brief.md:63-65) |
| F3 | PASS | brief.md:63-65 says why no allocation or crossing test |
| F4 | PASS | brief.md:70-88: gate cells, bar-cell rule (nf139), G1 +0.2%, start-up and CPU cells held (= gate-outcome.md:442, 449) |
| G1 | PASS | sheet section 8 (start-up images, validate oracle, `query run` 45 answers) |
| G2 | PASS | no stderr key of its own |
| H1 | PASS | sheet.md:13-16: one value, the plan |
| H2 | PASS | L4, L5, L16, L29(b), L36 are ONE-CRATE in plan (levers.md:49-50, 61, 74, 81); L16 and L36 now have the `Passes`, `Partition` seams |
| I1 | PASS | check-workorders.py |
| I2 | PASS | coverage.py |
| I3 | PASS (fixed) | tests.tsv:97-100 (enters, two seams); brief.md:55-58 counts |
| I4 | PASS (fixed) | brief.md:34-37 listing counts recounted; :102 window-nine with values (images.sh first), was `gate<rev>r$r`, `<images>@<rev>` |
| I5 | PASS | stub workspace 0/0 |
| J1 | PASS | check-quotes.py |
| J2 | PASS | check-ledger.py |
| J3 | PASS (fixed) | summary.md FACTORIES: six-member `LowerEnv`, the two seams and their services, `PlanPoint`; "private three" |
| K1 | **FAIL** | dataflow.dot (after the fixes): `PassesService::new` and `PartitionService::new` have no `builds` edge from any edge entry (only `LowerService::new` is built by the cli, sdk and probe entries); checks/dataflow_paths.py `_LINT_PARTS` omits them, though its probe composition builds both (dataflow_paths.py:291). Shared change 1 |
| K2 | PASS | dataflow.py: 0 failures |
| K3 | PASS | probe in the stub check, 0/0 |
| L1 | PASS | leaks.py |
| L2 | PASS | leaks.py |
| L3 | PASS | leaks.py; kinds through `KindVocabularies` |
| L4 | PASS | leaks.py, check-graph.py |
| M1 | PASS | relations and kinds through catalogs (`LowerEnv::Catalog`, `KindVocabularies`) |
| M2 | PASS | typing reads the catalog's shapes, not the parser |
| M3 | PASS | `RuleCut` keeps project-only and cross-file rules (api.txt partition types) |
| M4 | PASS | `lower` (per call) and `logical` (per worker) are separate calls |
| M5 | PASS | typing refusals kept verbatim (brief.md:43-47) |
| N1 | PASS (pages) | brief.md:122-124 |
| N2 | PASS (pages) | brief.md:122-124 |
| N3 | PASS | n: OWNS P38 (brief.md:116) |
| N4 | PASS | n |
| N5 | PASS | n |
| N6 | PASS (pages) | brief.md:122-124 |
| N7 | PASS (pages) | brief.md:108-109 |
| N8 | PASS (pages) | brief.md:108-109 |
| N9 | PASS (pages) | brief.md:108-109 |
| N10 | PASS | n |
| N11 | PASS (pages) | brief.md:122-124 |
| N12 | PASS | brief.md:101 PRICE_BY_CRATE over the five workloads |
| N13 | PASS (pages) | brief.md:122-124 |
| N14 | PASS (pages) | brief.md:122-124 |
| N15 | PASS (pages) | brief.md:122-124 |
| N16 | PASS (pages) | brief.md:122-124 |
| N17 | PASS (pages) | brief.md:122-124 |
| N18 | PASS (pages) | brief.md:122-124 |
| N19 | PASS (pages) | brief.md:122-124 |
| N20 | PASS (pages) | brief.md:122-124 |
| N21 | PASS (pages) | brief.md:122-124 |
| N22 | PASS | n: not per file |
| N23 | PASS | n: no cell |
| N24 | PASS | n |
| N25 | PASS (pages) | brief.md:122-123 |
| N26 | PASS (pages) | brief.md:122-123 |
| N27 | PASS (pages) | brief.md:122-123 |
| N28 | PASS (pages) | domain: 0 |
| N29 | PASS (pages) | no I/O: 0 |
| N30 | PASS | n |
| N31 | PASS | n |
| N32 | PASS | n |
| N33 | PASS | locked spec rows: `plan.lower` rules in/out, `plan.expansion` steps out, `plan.logical` rules in, nodes out |
| N34 | PASS | refusals show as rules in less planned rules out at `plan.lower` |
| N35 | PASS | brief.md:117 N and 4N |
| N36 | PASS | brief.md:117 `lower/*`, `passes/*`, `partition/*` through public `new` with `Kit::all_off()` |
| N37 | PASS | brief.md:116 OWNS P38; benchmarks/moves.tsv:428-432 `verify_cases` moved path-only (shared change 2 of recheck/domain-programs.md) |
| N38 | PASS (pages) | brief.md:122-124 |
| N39 | PASS (pages) | brief.md:122-124 |
| N40 | PASS (pages) | brief.md:108-109 |
| N41 | PASS (pages) | brief.md:108-109 |
| N42 | PASS | tests.tsv:97 `plan_enters_every_point` |
| N43 | PASS (pages) | brief.md:108-109 |
| N44 | PASS (pages) | brief.md:108-109 |
| N45 | PASS (pages) | brief.md:108-109 |
| N46 | PASS (pages) | brief.md:108-109 |
| N47 | PASS (pages) | brief.md:108-109 |
| N48 | PASS | reads no run counter |
| N49 | PASS | api.txt:189, 199, 201, 204 |
| N50 | PASS | api.txt:168-181 `PlanPoint` in lower/types.rs and its `From` |
| N51 | PASS | brief.md:110-114 four per-element places |
| N52 | PASS (fixed) | brief.md:115 (was cut short) = locked spec rows 6, 10; sheet 5t `passes/`, `partition/` public and injected (locked spec "Done when"); brief.md:36-42 |
| N53 | PASS | brief.md:120 |
| N54 | PASS (pages) | `GateKit` (brief.md:108); G1 brief.md:101 |
| N55 | PASS | brief.md:118 none |
| N56 | PASS | brief.md:107-124 |
| N57 | PASS | sheet.md:657, brief.md:52, :119 |
| N58 | PASS | none on the listing |
| N59 | PASS (pages) | brief.md:124 |

**Crate: FAIL on K1 only**, which needs the shared change below; every other line PASS after the fixes.

## Fixes made (each tagged `[changed: RECHECK 29 Nov: <line>: ..]`)
- brief.md:34-37 (I4): listing counts recounted after PROFILING (152: 135, 0, 17), was 123.
- brief.md:36-42 (C1, N52): lower/ with six collaborators; passes/ and partition/ public, injected; LowerService builds neither.
- brief.md:55-58 (I3, C7): 98 rows, the four new rows named.
- brief.md:102 (I4): images made first, window-nine named by value.
- brief.md:115 (N52): both SWAPPABLE PARTS entries completed (they were cut short).
- tests.tsv:95 (C7, N49): `lower_through_fakes` builds `LowerService` with all six collaborators.
- tests.tsv:98-100 (I3, C7, N52): `lower_enters_its_points`, `passes_that_mark_nothing_keep_findings`, `fixture_partition_is_carried`
  (profiling-beads/7-plan.md "Done when").
- summary.md FACTORIES and the private-concepts paragraph (J3).
- sheet.md 5t (D2, N49, N52): `LowerEnv` with six members; `expansion/steps/`, `partition/partitioned_rule/` at the listing's
  paths; `passes/`, `partition/` public traits with their services; PROFILING section says how they are injected.

## Shared-file changes needed (not edited)
1. checks/dataflow_paths.py `_LINT_PARTS` (after `"ryo_plan::lower::service::LowerService::new",`): add
   `"ryo_plan::passes::service::PassesService::new",` and `"ryo_plan::partition::service::PartitionService::new",`, so dataflow.dot
   has the edges' `builds` edges to both factories (K1). The cli's `run` and the SDK's `Linter::new` compositions include
   `_LINT_PARTS`. (Validate's `ryo_validate::outbound::judge::factory::plan<L: ryo_plan::Lower>(L)`, inbound/validate/api.txt:78,
   takes a built `Lower`, so its composition needs nothing more.)


## After shared fixes 29 Nov

Shared-file pass of bead ryo-fmx3.1.13.23.4.166 (RECHECK-SHARED 29 Nov), every change tagged `[changed: RECHECK-SHARED 29 Nov: ..]`.
After it, from the contracts folder: every `checks/check-*.py`, `leaks.py`, `dataflow.py`, `coverage.py`, `profiling.py static` and
`decisions.py` print no failure (0/0), and the cold stub workspace (`stub-workspace.py`, 31 packages with the probe,
`RUSTFLAGS='-D warnings' cargo check --all-targets --offline`, a new target directory) builds with 0 errors and 0 warnings.

| Line | Result | Decided by (file:line) |
|---|---|---|
| K1 | PASS | checks/dataflow_paths.py:20-21 (`_LINT_PARTS`); dataflow.dot:416 (3 `builds` edges, from `ryo_cli::resources::run`, `ryo::linter::Linter::new`, `ryo::query::run`); `PartitionService::new` dataflow.dot:413 |
