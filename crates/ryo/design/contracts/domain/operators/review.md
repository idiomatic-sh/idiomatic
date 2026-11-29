# domain/operators: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.145)

Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md (M6, M7, M8, M17, M46), checks/review-prechecks.md, dataflow.md, leaks.md,
gate-outcome.md, stub-compile.md, tm-entries.md, tm-violations.md, and this crate's sheet.md, api.txt, summary.md, brief.md,
moves.tsv, tests.tsv. Code: the tip's `values/src/domain/finish_plans/{arguments/*/types.rs, types.rs, expressions/types.rs}`
and `plan_parts/types.rs` at 2a207464c, read through `git show`.

Scripts run (from the contracts folder): check-plain, check-types, check-quotes, check-graph, check-di, check-files,
check-workorders, coverage, tests-coverage, leaks, dataflow, decisions, check-ledger. Not run: stub-workspace.py and cargo (the
brief). A4, A5, B4, I5 and K3 are judged from stub-compile.md's last result (29 Nov re-run after the describe drop: 21 listings,
cold `cargo check --all-targets -D warnings`, 0 errors, 0 warnings, the composition probe included) and from reading the
listing. The stub compile could not catch the B4 and A2 defects below: an opaque struct is written with a private marker, and
the probe never builds an `OperatorCall`.

Every changed line is tagged `[changed: REVIEW 29 Nov: <check>: ..]` or `[new: REVIEW 29 Nov: ..]` in api.txt, sheet.md (5r, 5t,
7, 10), summary.md, brief.md, moves.tsv and tests.tsv.

## The checks

| Check | Before | Fix | After |
|---|---|---|---|
| A1 three sections, then NO LONGER PUBLIC | FAIL: the `Profile` ledger (trait, 7 methods, `ProfileService`, 4 impls, 13 types) sat after FACTORIES under a heading of its own (api.txt:361-387 before) | the interface and its types moved into USE CASES, the service and its impls into FACTORIES | PASS |
| A2 use cases and the types they reach | FAIL: (1) the SURFACE pass made private what callers need: `FileBuffers::ended` (execute ends each file; execute sheet 532), `PreparedProgram::summary` with `StepSummary`, `ColumnOrigin`, `RowFailure`, `StepTest` (the screen, DECISIONS 9.1), `PreparedProgram::rule_demands` (programs sheet 264), `BoundComparison::holds` and `PredicateOutcome` (plan sheet 9); (2) 22 argument structs were opaque, so plan (`PlannedRule.steps: Vec<OperatorCall>`) could not build a call | (1) public again, each with its caller; (2) fields listed (B4), with the expression types they reach | PASS. `OperatorCatalog` (5 methods) and `Profile` (7) are concept interfaces of a domain crate; `use-case-methods` does not reach a domain crate (tm-violations V34, V35 FIXED). `ParameterName` is shared vocabulary (one definition, B3), named by plan, programs, lint and the SDK |
| A3 ports declared by their user | PASS: `PlanInputs`, `Resources` are `run`'s handles (run/interface.rs), implemented by execute and project | none | PASS |
| A4 an implementer has everything public | PASS by stub-compile.md (0 errors); by reading, execute and project have `FileBuffers`, `FactRows`, `HeldRows`, `RunPhase` and the store's handles | the fill's new parameter (`&mut FileBuffers<S>`) is public | PASS, until the reconcile's stub compile re-runs (the probe's `FileInputs::fill` must change: below) |
| A5 everything else private, with a reason | FAIL: the reasons on `ended`, `summary`, `rule_demands`, `holds`, the screening and expression types ("no caller outside the crate needs it") were false | made public; the readers of the two new values (`SharedItems::items`, `SharedExpression::expression`) listed private with their reason | PASS |
| A6 one factory per adapter | FAIL: `ProfileService` had no `new`, only `Default` (each caller built it itself) | `ProfileService::new() -> Self` in FACTORIES; `impl Default` under NO LONGER PUBLIC | PASS |
| A7 listing-diff in DONE WHEN | PASS: brief.md 7, first line | none | PASS |
| B1 no Option | PASS by check-plain; but the opaque `CaptureArguments` hid the tip's `separator: Option<LiteralText>` | `CaptureSeparator::{Unwritten, Written(LiteralText)}` (the tip's own `OptionalColumn` form) | PASS (check-plain: 0) |
| B2 no bare primitives | PASS (check-plain: 0) | the new lines use newtypes (`SourceOrdinal`, `AliasName`) | PASS |
| B3 one definition per concept | PASS for this crate | making the expression types public met ryoql's newly listed `Expression` and `ColumnReference` (query syntax, another concept): ours are `PlanExpression` (the tip's name) and `ExpressionColumn` | PASS (check-types: no operators line). ryoql's `Alias` restates `SourceAlias` (below) |
| B4 every enum its variants, every struct its fields | FAIL by reading: 22 argument structs and `ColumnReference`, `ExpressionPair`, `RowComparison`, `RowsArguments` listed no field (api.txt:175-208 before, "moved, not changed") | the tip's fields, and the 20 types they name (`AsOfBound`, `OutputColumn`, `Side`, `Direction` with its 8 variants, `EdgeKeys`, `CountedRows`, `ExtendedValue`, `ConstantRow`, `CapturedText`, `OptionalColumn`, `CaptureSeparator`, `SelectSource`, `SelectedColumns`, `SelectItem`, `RowCondition`, `ProbeMark`, `SourceOrdinal`, `CountMark`, `SourceAlias`, `AliasName`); the tip's two `Arc`s are `SharedItems`, `SharedExpression` (as `SharedRows`), each with a `From`, and `SharedRows` gains `From<RowsArguments>` | PASS (stub compile to re-run) |
| B5 no layout word | PASS: no `Vec<u64>`, slots or cell list; `NodeRows`/`FactRows` are relational rows; `AdmittedSubjects(&[CellWord])` is a lent set of file subjects; `ConstantRow.cells` is the tip's field name for a constant row's literal texts | none | PASS |
| C1 long-lived dependencies through `new` | PASS: the four services take none; `FileBuffers::open` takes the injected factory | `ProfileService::new` | PASS |
| C2 no method takes or returns the store | FAIL (check-di): `FileBuffers::store` returns it (api.txt:114 before), `PlanInputs::fill` takes it (:292 before) | `PlanInputs::fill(&mut self, RelationInput, &Demand, &mut FileBuffers<S>)`: the fill reaches the store through the buffers that hold it | FAIL on `FileBuffers::store` only (api.txt:121, check-di). PATTERN.md section 7 allows a scratch to lend its own state to its owner; owner question 10 |
| C3 methods take only what they act on | PASS: `run` takes the program, the node, the worker's buffers, the file's inputs and resources; `prepare` takes the program and the dictionary it binds into, once per worker at execute's `open` (M8) | none | PASS |
| C4 generic injection; Env past three or another crate's service | PASS: `Run<S>`, `impl PlanInputs<S>`, `impl Resources`; no service holds a collaborator | none | PASS |
| C5 `dyn` only where crossed once | PASS: only the language's `&mut dyn TableFill` per filled column; DONE WHEN greps `dyn` of every interface | `Profile` added to that grep | PASS |
| C6 only edges name concrete types | PASS in this listing | callers get `ProfileService` from the edges (below) | PASS |
| C7 fixtures; a test through fakes | PASS: run/fixtures.rs, `plan_inputs_contract`, `resources_contract` (tests.tsv:177-178), the run scenarios over a test store | none | PASS |
| D1 spec matches namespace | PASS: `domain-operators` is `idiomatic.arch/domain` (tm-entries.md:57) | none | PASS |
| D2 primitive file names | FAIL (check-files): `src/{prepare,run}/acceptance.{feature,rs}` (moves.tsv:391, 392, 397, 398) | features to `tests/features/{prepare, run}.feature`, steps into `tests/bdd.rs` (moves.tsv, tests.tsv:144-147); 5t gains `profile/`, `run/groups/`, the two new values | PASS (check-files: none) |
| D3 one trait per concept; no I/O in domain | FAIL: `Profile::configure(&Path) -> Result<(), io::Error>` and `flush` open and write the STEP-COSTS file (build 139's `values/src/profile.rs`, moved whole by M46) | none: M46 says move, PATTERN says no I/O; owner question 9 | FAIL (profile/ only) |
| D4 length; no catch-all names | PASS: no `common`/`utils`/`shared`/`helpers` directory (the `shared_*` values are value directories named for their value) | none | PASS |
| D5 imports; IMPORTS = MAY IMPORT | PASS (check-graph: 0) | none | PASS |
| E1 no open tm-violations row | PASS: V4, V18, V29, V34, V35, V62, V80 FIXED; the line-184 table row is met by tm-entries.md:56-59 | none | PASS |
| E2 crate entry at the new path | PASS: `crate-operators` (tm-entries.md:56) | none | PASS |
| E3 re-pointed rules | PASS: `operator-meaning-once` (:59), `item-fixtures` (:206) | none | PASS |
| E4 new rules drafted | PASS: `no-cell-copies` (:387), `static-domain-interfaces` (:325), `test-only-features` (:388); `env-beside-struct` (:340) has no use here | none | PASS |
| F1 each live gain names a listing item | FAIL: sheet section 7 rows 12, 21, 22, 25, 36, 37 named `PlanInputs::Rows`, `plan(.., InternUseCase)`, `facts(relation, &Demand)`, `into_store()` and "an index over an input made before the kernel" (withdrawn by M7) | each row names today's item (`Prepare::prepare`, `PlanInputs::{fill, facts}`, `FileBuffers::ended`, M7's in-kernel pull) | PASS |
| F2 hot data stays in the store | PASS: handles and `Copy` readers, `NodeRows::Materialized(S::Reader)`, no owned cell list; the fill's spare the one exception (brief DO NOT) | none | PASS |
| F3 allocation and crossing tests | PASS: tests/allocation.rs, `crossings_per_kernel_run`, `groups_read_each_key_cell_once_per_insert_and_compare` | none | PASS |
| F4 PERF TO HOLD complete | FAIL: the no-copy gain had no cell; row 13 had no figure or cell and is not delivered under M8 | each improvement with its figure and its cell (gate-outcome rows 164, 168, 169); row 13 marked OWED under M8 | PASS here; gate-outcome.md must say the same (below) |
| G1 benchmarks still build | PASS: benches/performance (graphs, kernels) moved; DONE WHEN builds them | the bench line states its expected result | PASS |
| G2 stderr keys and events | PASS: `ryo::node_counters` from `FileBuffers::counts`; STEP-COSTS from `Profile` | none | PASS |
| H1 owns one thing | PASS: "what an operator call means"; the ledger is the cost of running a call (noted in section 1; its place is owner question 9) | Owns note | PASS |
| H2 each lever inside the crate | PASS: sheet 7 aim 3; the levers that cross do so through other crates' own halves (the language's fill, symbols' dictionary, plan's pushed condition) | none | PASS |
| I1 no open choice; DONE WHEN commands | FAIL (check-workorders): brief.md:85 prose | six command lines (price-line-run, price-root-split per bench, price-malloc-calls, nm, window-nine + window-table), each with its expected result; the MOVE line sending execution_domain's constants to the dropped `describe` corrected | PASS (check-workorders: none) |
| I2 moves cover the concept | PASS (coverage: 0 failures) | profile row names interface.rs, types.rs; two new-file rows | PASS |
| I3 tests carried; port contract tests | PASS: tests.tsv with reasons; `plan_inputs_contract`, `resources_contract` | none | PASS |
| I4 DONE WHEN runs as written | FAIL: line 85 prose; the bench line had no expected result; "the 178 rows" did not match tests.tsv (241) | fixed | PASS |
| I5 contracts compile together | PASS (stub-compile.md 29 Nov) | none here | PASS before; the reconcile's stub compile decides after |
| J1 quotes match | PASS (check-quotes: 0) | none | PASS |
| J2 ledger fates | PASS (check-ledger: 0) | none | PASS |
| J3 summary matches listing | FAIL: it showed `describe`, `fill(.., store: &mut S)`, the wrong private list, and promises 1-3 against M7 and M8 | rewritten to the listing; `Profile`, `ProfileService::new`, the public-again items; decisions 9 and 10 | PASS |
| K1 dataflow.dot nodes match | FAIL: `Profile` was a `<port>` with no factory node (outside USE CASES; no `new`) | listing fixed; dataflow.py regenerated: `Profile <interface>`, `ProfileService <adapter>`, `ProfileService::new() <factory>` | PASS |
| K2 dataflow.py | PASS (no operators line) | none | PASS (no operators line; the 14 failures are other crates') |
| K3 composition probe | PASS (stub-compile.md section 1) | none here | the probe's `FileInputs::fill(.., _store: &mut Store)` (checks/dataflow_paths.py:679) must take `&mut FileBuffers<Store>` before the reconcile re-runs it |
| L1-L4 no leaks | PASS (leaks.py: no operators line) | the new types name no language or rule | PASS |

Fails before: A1, A2, A5, A6, B4, C2 (2), D2, D3, F1, F4, I1, I4, J3, K1. Fails after: C2 (`FileBuffers::store`, owner
question 10) and D3 (the ledger's file I/O, owner question 9).

## Needs other crates (for the reconcile pass)

1. **execute, project**: their private `PlanInputs::fill` takes `&mut FileBuffers<S>` and writes the filled relation through
   `FileBuffers::store` (execute api.txt:139 note, project api.txt:106); execute calls `FileBuffers::ended` per file (now public).
2. **checks/dataflow_paths.py**: the probe's `FileInputs::fill` (line 679) takes `&mut ryo_operators::FileBuffers<Store>`;
   regenerate the stub workspace and re-run the probe (A4, I5, K3).
3. **plan**: builds each argument struct by its listed fields, the expressions as `PlanExpression`/`ExpressionColumn`, the two
   shared values by `From` (`SharedItems`, `SharedExpression`, `SharedRows`), and binds and tests through
   `BoundComparison::holds`. **screen**: reads `PreparedProgram::summary` and `StepSummary`. **programs**: reads
   `PreparedProgram::rule_demands`.
4. **execute, project, programs, lint** (and the SDK and command-line compositions): `Profile` is handed in through `new`
   (a type parameter `P: Profile`, or their environment trait), the edges calling `ProfileService::new()`; no library crate
   names `ProfileService` (C1, C6). Their `# DATAFLOW` CALLS lines stay.
5. **ryoql**: its `Alias::{Unwritten, Written(ryo_operators::AliasName)}` (ryoql api.txt:118-120) restates operators'
   `SourceAlias` (B3, one definition per concept); ryoql is above operators, so it can name `ryo_operators::SourceAlias`.
6. **gate-outcome.md** rows 97 and 164: row 13 (the frozen prepared set shared by every worker) is not delivered at this build,
   since M8 prepares per worker as build 139 does; the ten-worker cells hold at build 139, and the improvement is owed to the
   later iteration, or the cell reports OWED.
7. **checks/crate-map-from-moves.py**: re-run (this moves.tsv changed: acceptance rows, the profile row, two new rows).
8. **checks/check-di.py and REVIEW-CHECKLIST.md C2**, if the owner takes decision 10 (a): exempt a value's lend of a store it
   owns to its owner (`FileBuffers::store`, execute's `ScanScratch::store`).

## Owner questions (sheet section 10; summary "Open")

9. **The step ledger writes a file from a domain crate (D3).** Recommend: the ledger keeps its entries in memory and
   `flush(&self) -> LedgerLines` hands them back; the SDK edge writes the file (`configure` becomes `open(&self)`, no path).
   No I/O in the domain; the ledger's clock and keys stay build 139's; only the two edge calls change.
10. **`FileBuffers::store` lends the worker's store to the buffers' owner (C2).** Recommend: keep the one lend and exempt it
   in C2 and check-di.py. PATTERN.md section 7 already allows it, and forwarding each store call through `FileBuffers` would
   only rename the store.
