# domain/plan: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.147)

Brief: `briefs/rereview.md`. Scripts were run on a scratch copy of the contracts folder, so that their written outputs
(DECISIONS.md, dataflow.*, coverage.tsv, tests-coverage.tsv) do not clash with the other reviewers. Scripts run:
check-plain, check-types, check-quotes, check-graph, check-di, check-files, check-workorders, coverage, tests-coverage,
leaks, dataflow, decisions, and check-ledger. Not run (as the brief says): stub-workspace.py and cargo. A4, A5, B4, I5 and
K3 are judged from the last recorded results and from reading: stub-compile.md (29 Nov re-run: 0 errors, 0 warnings) and
dataflow.md:3 (the probe: 0 errors, 0 warnings). The reconcile pass re-runs both for every crate.

Biggest finding: mechanisms.md M9 (REVERT: "lowered per catalog and split per query at load, merged per worker at `open`,
as today") had reached this crate's brief only as a MOVE line. The listing, the sheet and the tests still promised the one
pack plan that M9 withdraws: one `StepNumber` space, `query_batch`'s split gone, `SharedSteps` private and "no caller
merges plans again". The merge cannot move to execute either, because its hash-consing (`SharedSteps`) is this crate's.
Fix (move, don't redesign):
- `lower` lowers each pack alone and splits it per rule into `PlannedRule.steps` (`query_batch`, lower.rs:175-204;
  `finish_plan`, lower.rs:207-249).
- `logical(plan, rules, then)` merges the given rules through `SharedSteps`, as `ReaderPlan::append` does
  (shared.rs:42-63). It hands `then` a `StepNodes` (build 139's `Bound.slots`).
- Programs' binding calls `logical` at execute's `open`, once per worker.

## The checks

| check | before | evidence (before) | fix | after |
|---|---|---|---|---|
| A1 | PASS | api.txt: `# USE CASES`, `# PORTS` (none), `# FACTORIES (not a contract)`, `# NO LONGER PUBLIC` | none | PASS |
| A2 | FAIL | api.txt:45-48: the use case `Lower` has three methods (`judge`, `logical`, `lower`), and only `lower` is named like the trait. PATTERN.md section 2 allows several methods on a domain concept, and tm-violations.md V36 was fixed that way: the checklist and the pattern disagree | owner question: sheet decision 8 and summary decision 8, recommending that a domain concept keep the methods its callers ask for | FAIL (open: owner) |
| A3 | PASS | `# PORTS`: none; the crate needs no port | none | PASS |
| A4 | PASS | no port to implement; stub-compile.md 29 Nov: 0 errors, 0 warnings | none (reconcile re-runs) | PASS (judged) |
| A5 | FAIL | the five crate-private concepts (sheet 5t) had no reason under NO LONGER PUBLIC; the `SharedSteps` reason ("one pack plan ... no caller merges plans again") contradicted M9 | a REVIEW comment block under `# NO LONGER PUBLIC` names the private concepts and their value types, with the reason; `SharedSteps`, `query_batch` and `ReaderPlan` reasons restated for M9 | PASS |
| A6 | PASS | dataflow.dot: only edge entries n3, n5 and n13 build `LowerService::new` (n150); validate's factory n250 takes an `L` | none | PASS |
| A7 | PASS | brief.md DONE WHEN: `cargo public-api ... listing-diff.py ryo_plan` | none | PASS |
| B1 | PASS | check-plain: 0 | none | PASS (script, after: 0) |
| B2 | PASS | check-plain: 0 | none | PASS (script, after: 0; `&[RuleOrdinal]` passes) |
| B3 | PASS | check-types: 725 types, 0 defined twice | none | PASS (727 types, 0 twice) |
| B4 | PASS | stub-compile.md 29 Nov | none (reconcile re-runs) | PASS (judged) |
| B5 | FAIL | api.txt `ContextTable.rows: Vec<Vec<ContextCell>>`, a grid of cells in a signature; `Crossing.rows: CrossingRows` ("rows") | `ContextTable.entries: Vec<ContextEntry>`, `ContextEntry(pub Vec<ContextValue>)`, `ContextValue` (was `ContextCell`); `CrossingBound` and `Crossing.bound`; the same data and cases | PASS |
| C1 | PASS | `LowerService::new(E::Compare, E::Catalog, E::Operators)` | none | PASS |
| C2 | PASS | check-di: nothing for plan | none | PASS (script) |
| C3 | PASS | `lower(LowerRequest)`, `judge(&CheckedQuery, &KindVocabularies)`, `logical(&Plan, ..)` | `logical` takes the rules it merges, which is what it acts on | PASS |
| C4 | PASS | `LowerService<E: LowerEnv>` (form B: three other crates' services) | none (the stale `<C, R, O>` text is J3) | PASS |
| C5 | PASS | no `dyn` (sheet 9) | none | PASS |
| C6 | PASS | only the SDK and cli compositions name `LowerService` and the env marker | none | PASS |
| C7 | FAIL | `fixtures.rs` gives a `Lower` for callers, but no tests.tsv row drives `LowerService` through fakes | tests.tsv `lower_through_fakes`: `LowerService::<TestEnv>` over test fakes of `Compare`, `Catalog` and `OperatorCatalog`, reading back the recorded calls | PASS |
| D1 | FAIL | sheet 9: "`crate-plan` and `nu-hex-plan` entries are new"; plan is a domain crate (`domain-plan`, tm-entries.md:74) | sheet 9 corrected | PASS |
| D2 | PASS | check-files: nothing for plan | new `lower/step_nodes/{value.rs, value_test.rs}` beside `lower/step_nodes.rs` (sheet 5t, moves.tsv) | PASS (script) |
| D3 | PASS | `lower/interface.rs` with `service.rs`; five private concepts likewise; no I/O | none | PASS |
| D4 | PASS | no catch-all names in sheet 5t | none | PASS |
| D5 | PASS | check-graph: 0; sheet `IMPORTS:` equals brief MAY IMPORT (table, symbols, relations, operators, ryoql) | none | PASS (script) |
| E1 | PASS | tm-violations.md: V5, V19, V36, V44, V73, V76 all FIXED | none | PASS |
| E2 | PASS | tm-entries.md:73-74 `crate-plan`, `domain-plan` at `crates/domain/idiomatic-sh-ryo-plan` | none | PASS |
| E3 | PASS | tm-entries.md:239 (`fact-reads-through-lookup`), :243 (`relation-columns-by-name`) re-pointed | none | PASS |
| E4 | PASS | `static-domain-interfaces` (tm-entries.md:325), `env-beside-struct` (:340), `no-cell-copies` and `test-only-features` (section 6) drafted | none | PASS |
| F1 | FAIL | sheet 7 had no rows 23 or 53 (perf-gains.tsv names domain/plan on both); rows 8, 20 and 35 were kept by the one pack plan that M9 reverts | sheet 7: row 23 (`Crossing.subject`) and row 53 (`RuleCut::FileLocal`) added; rows 1, 8, 20 and 35 restated against `PlannedRule.steps`, `logical` and `StepNodes` | PASS |
| F2 | PASS | no hot data: every type is load-time (sheet 9) | none | PASS |
| F3 | PASS | no hot data; brief 4 states why there is no allocation or crossing test | wording: `logical` runs per worker at `open`, still never per file | PASS |
| F4 | FAIL | brief 5 listed only Python start-up. gate-outcome.md:96, :103, :110 and :117 also assign the four Python CPU cells (about -0.083 s, "one admission and lowering") to plan, programs and lint. The RUF100 claim ("lowered in the same batch as its 410 producers") contradicts M11 | brief 5: start-up and the four CPU cells, each with its figure and cell; states that under M9/M11 the 64 ms is not this crate's in this build, so a cell without it is OWED on programs and lint | PASS |
| G1 | PASS | sheet 8: no benchmark names a plan item; `price-root-split.py` "lower" bucket | none | PASS |
| G2 | PASS | benchmarks/sheet.md:293's stderr keys are lint's and the harness's | line added to sheet 8 | PASS |
| H1 | FAIL | api.txt:9 and sheet 1: "lowered to one plan of shared steps, and what that plan decides" | "the plan: each pack's checked rule programs lowered once and split into one plan per rule, with what each rule's plan decides ..." | PASS |
| H2 | FAIL | under M9, row 20's merge would have run in execute against a `SharedSteps` private to plan: the lever spans two crates, or the hash-consing is written twice | the merge is `Lower::logical`, inside this crate (sheet 7 Aim 3) | PASS |
| I1 | FAIL | check-workorders: brief.md:71 and :74 are not commands | the frozen answers as a `cargo test -p idiomatic-sh-ryo resources::query::run::command_test` line; G1 as the `price-root-split.py` loop; G2 and start-up as the gate-outcome `window-nine.sh` loop | PASS (script) |
| I2 | PASS | coverage.py: 13,719 tip files, 0 failures | shared.rs split into 42-63 (plan) and 1-41,64-84 (execute) | PASS (script) |
| I3 | PASS | tests.tsv: every tip and main test has a fate; no ports | 3 rows added, 3 restated for M9 | PASS |
| I4 | FAIL | brief DONE WHEN "python3 C/../validate-oracle/classify.py over the regenerated oracle" (prose); counts stale (moves 119, now 147; tests 75, now 94; listing 111, now 123) | the oracle line is a runnable sequence: place the harness, dump, classify, remove; every count recomputed | PASS |
| I5 | PASS | stub-compile.md 29 Nov: 0 errors, 0 warnings | none (reconcile re-runs) | PASS (judged) |
| J1 | PASS | check-quotes: 1,666 checked, 0 failures | new quotes (`shared.rs:52`, `lower.rs:120`, `:202`) | PASS (script, after: 0 failures) |
| J2 | PASS | check-ledger: 305, 0 failures | none | PASS (script) |
| J3 | FAIL | summary FACTORIES `LowerService<C: Compare, R: Catalog, O: OperatorCatalog>`, `new(C, R, O)`; sheet 5b, 5t (tree and TM line) the same; listing is form B `LowerService<E: LowerEnv>` | summary, sheet 5b and 5t restated to form B; summary updated for M9 and B5 | PASS |
| K1 | PASS | dataflow.dot n147-n150 (`Lower`, `LowerEnv`, `LowerService`, `LowerService::new`); edges: implements (595), env calls Compare/Catalog/OperatorCatalog (743-745), builds (812), callers n153, n250 | none (`StepNodes` is a value, not a node kind dataflow.py draws) | PASS |
| K2 | PASS | dataflow.py: 0 failures | none | PASS (script, after: 0 failures) |
| K3 | PASS | dataflow.md:3: probe 0 errors, 0 warnings; the probe names no `ryo_plan` call that changed | none (reconcile re-runs) | PASS (judged) |
| L1 | PASS | leaks.py: 0 leaks | none | PASS (script) |
| L2 | PASS | leaks.py: 0 leaks; sheet 5L | none | PASS (script) |
| L3 | PASS | kinded relations are the catalog's (`Catalog::kind_column`), sheet 5L | none | PASS |
| L4 | PASS | no benchmark path in moves.tsv; check-graph 0 | none | PASS |

Fails before: A2, A5, B5, C7, D1, F1, F4, H1, H2, I1, I4, J3 (12). Fails after: A2 (owner question). Plus the owner rule
"move, don't redesign" (M9), which no single row checks: applied.

## Needs other crates (for the reconcile pass; not edited here)

1. **domain/programs (M8, M9).**
   - Call `Lower::logical(plan, rules, then)` from the binding at execute's `open`, with the worker's rules, and keep
     `StepNodes` per worker.
   - `Programs::plan -> &PreparedProgram` (one load-wide program) and sheet 5's "plan `lower` over the whole load (one
     lowering, equal steps shared)" are the withdrawn one-plan shape.
   - Programs groups packs as `prepare_many` does: one pack per module catalog of two or more queries without
     observations, else one pack per rule with its producers (M11).
   - `ReaderPlan::add`'s host aliasing (shared.rs:17-40) is the binding's to keep or drop.
2. **application/execute.**
   - Hold the merged program and `StepNodes` in the worker's scratch.
   - plan's moves.tsv now gives shared.rs 42-63 to plan (`logical`) and 1-41, 64-84 to execute's
     `scan_scratch/value.rs`. Execute's NO LONGER PUBLIC line for `ReaderPlan` should say so.
3. **application/screen, application/project (cross_file).**
   - Map a rule's `Crossing.step` to a node through `StepNodes::node`. Screen sheet 5s says "by the same identity",
     which M9 and UNKNOWNS.md U-STEP rule out.
   - Read `Crossing.bound: CrossingBound`, not `Crossing.rows: CrossingRows` (screen/sheet.md:396).
4. **domain/operators.**
   - Sheet line 777 (row 20, "with one pack plan ... equal steps are one node") is stale: the merge is plan's
     `logical`, per worker.
   - Still needed from before: `OperatorCall::inputs` and the renumbering of a call's input steps. `SharedSteps::append`
     and the split depend on them.
5. **gate-outcome.md.** The Python start-up estimate (about 235 ms) and the four CPU cells (-0.083 s) count RUF100's
   64 ms re-lowering as removed. M11 keeps that re-lowering as today. Restate the estimate, or mark those cells OWED on
   programs and lint.
6. **domain/ryoql.** Its DONE WHEN regenerates the same validate oracle ("classify.py on the regenerated oracle"). Plan's
   brief now spells the regeneration as one command; make the two the same command.
7. **mechanisms.md "What changed where".** Add plan's listing to the listings M9 changed (it named only the brief).
8. **DECISIONS.md.** Regenerate with `checks/decisions.py`. It picks up plan decision 4's MOVE line and the open
   decision 8.

## Owner questions

- **Sheet decision 8 / summary decision 8: A2 for a domain concept.** Should `Lower` keep its three methods (`lower`,
  `logical`, `judge`), or be split into three one-method concepts?
  - Recommendation: keep the three methods, and read A2 for a domain crate as "one trait per concept, named for its
    directory, with the methods its callers ask for" (PATTERN.md section 2; V36).
  - Why: `lower` and `judge` must run the same typed checks (one path, promise 4).
  - The other way: three concepts (`Lower`, `Logical`, `Judge`), each with a service and an environment. Validate's
    factory bound then changes to `Judge`.
