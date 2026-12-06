# Build domain/plan

BEAD: ryo-fmx3.1.13.23.5.10            WORKTREE: /workspaces/ryo-build/plan
BRANCH: claude/ryo-tree-plan            PR BASE: claude/ryo-tree-language
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-plan  (library ryo_plan)

At this crate's migration, the [package spec and path crosswalk](spec.md) and
[BUILD §2.1](../../BUILD.md#21-domain-package-test-acceptance) supplies the
destination layout and Cargo commands for package-level contract, allocation and replay suites. Carry the
named tests, budgets and native harnesses below into the updated inventory. The
[domain test suites](../../PATTERN.md#domain-test-suites) define the support roles and fixture manifests.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.10 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.11 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The crate lowers RyoQL programs into the plan the engine runs. When rules load, `Lower::lower` lowers each compatible
catalog group once and splits it into one plan per rule; the passes, the kind check and the cut (which steps run per
file, what crosses between files) run inside lower. Programs calls logical for one rule at load and for each
compatible load's merged bindings per target language before workers start. Judge runs the full typed checks for
validate or query run. Lint invokes validation only to explain a refused lowering (D3).

Paths used below: C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts; L =
crates/ryo/crates/query_language/src/domain/plan_lowering, Q = crates/ryo/crates/query_language/src, V =
crates/ryo/crates/values/src/domain, X = crates/ryo/crates/executor/src (all at 2a207464c unless named).

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface (production items through FACTORIES) |
| moves.tsv | every file or range to move, from where, and how it changes (160 rows) |
| tests.tsv | every test that must pass (182 rows) |
| sheet.md | the evidence: 5a `Lower`, 5b how it is built, 5c the cut, 5d types, 5g domain pattern, 5t Files, 7 perf gains, 8 benchmarks, 9 checks, 10 decisions, Profiling |
| spec.md section 7 | the typed refusals `judge` makes: the 33-row table, the order, the answers that change |
| C/mechanisms.md | M9, M11, M48 |
| C/BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |
| C/upgrades.md | The speed upgrades this crate carries are in `upgrades.md` sections 2 and 3; they are part of this build, not later. |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`
   `<out>`, build 139's lock beside it, resolved offline. Tests use local mocks for the seven imported contracts.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (7) | idiomatic-sh-ryo-table, -tree, -symbols, -relations, -operators, -ryoql, -measure (the injected adapter) |
| Outside crates (build 139's versions) | rustc-hash =2.1.3, hashbrown =0.17.1, thiserror =2.0.20, regex-automata =0.4.18, regex-syntax =0.8.11 |
| Dev | divan =0.1.21 |
| Never | language, matching, values, executor |

symbols is imported because operators' `Compare::bind(Function, TextBytes)` takes `ryo_symbols::TextBytes` (then
`BoundComparison::holds` per kind); tree because `logical` builds `TreeInput.columns: &[ryo_table::ColumnNumber]`.
Needed
from operators (its work order): `OperatorCatalog::inputs` (finish_plans/service.rs 1-94, moved; operators decision 16),
`OperatorCatalog::shape`.

Decisions in force (spec.md section 10; DECISIONS.md, domain/plan):

| # | Decision |
|---|---|
| 1 | the cut is the plan's (`PlannedRule.cut`), with operators' `OperatorCatalog::shape`; the partition/ and demand.rs rows |
| 2 | operators own `OperatorCall`; plan owns `Plan`, `PlannedRule`, `Cut`; argument reading stays in plan's expansion |
| 3 | plan answers steps, headings or the refusal through `judge`; inbound/validate assembles the report |
| 4 | each pack split per rule at load, merged per call for each compatible load and target through `logical` (M9) |
| 5 | main's 20 kind rows and 8 cut rows restated, the cut test written, main's optimizer tests not carried |
| 6 | the cut matches the typed `OperatorCall` variants it needs (select, axis, antijoin, the joins) |
| 7 | computed columns typed and checking continues (up to 694 + 13 oracle mutant rows change) |
| 8 | `Lower` keeps its three methods (checklist A2 for a domain crate) |
| 9 | a lint load only lowers; the typed checks run in `judge`, asked only for a rule lowering refused (owner D3) |
| 10 | `logical` keys a step by the step alone, each given base by its alias (`WorkerRule.given`); a node runs per file when any rule runs it per file |
| 11 | `judge` with observations: no kind check, the typed checked step count or its deferred error |
| 12 | the kind check binds each pattern when asked, per rule, as `names_kind` |
| 13 | an observing rule's pack refusal is `PlanError::UnplannedPack`, build 139's joined lines |
| 14 | `Steps` carries every fact the cut reads; `PartitionedRule::new` |
| 15 | `Plan.relations: Vec<PlanRelation>`; the cut's `origin` and `native_child` move here |
| 16 | Owner D7: take upgrades 2 and 3 in this build; one batch lowering and admission from retained shapes |
| 17 | Accepted D8: tests and probes mock imported traits locally; plan exports no test code and has no Cargo features |

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean | exits 0, no warning | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-plan --all-targets --all-features --offline` | Builder |
| S2 | Public API equals api.txt | listing-diff prints nothing | cargo public-api and listing-diff.py | Builder |
| S3 | Local service behavior | All 182 plan test rows pass; B2 verifies the listing | cargo test -p idiomatic-sh-ryo-plan | Builder |
| S4 | checklist A to N | every line PASS or `n/a` with its reason | section 4 | Builder, Integrator |
| S5 | Historical plan answers | Judge preserves projected headings, typed step counts and located refusals | I4 and I5 | Builder |
| S6 | G1 instructions, this crate | +0.2% or less against build 139 where at least 1% of build 139's total, on fastapi, dagster, hono, ripgrep, root (gate-nocopy.md:13, :70-73) | `PRICE_BY_CRATE=1 price-root-split.py`, `CRATE ryo_plan` | Integrator |
| S7 | G1 program total | +0.2% or less on the same five (gate-nocopy.md:13, :77-78) | the same run, `TOTAL` | Integrator |
| S8 | G3 allocator calls | no workload more than build 139 +0.5% (gate-nocopy.md:15, :88-96) | `price-malloc-calls.py` | Integrator |
| S9 | G2 peak, dagster (row 7) | one-worker peak heap on dagster within fresh reference median × (1 + fresh NF); Python CPU and startup improve beyond NF | I9 matched windows | Integrator |
| S10 | G2 peak, fastapi (row 7) | one-worker peak heap on fastapi within fresh reference median × (1 + fresh NF); Python CPU and startup improve beyond NF | I9 matched windows | Integrator |
| S11 | G4 holds | 0 test-only symbols in tm, vec, vec_ts, vec_rust (gate-nocopy.md:16) | `nm` | Integrator (gate .27) |
| S12 | start-up cells, first language | zero-file start-up on dagster, Django, pandas, fastapi within fresh reference median × (1 + fresh NF); Python CPU and startup improve beyond NF | I9 matched windows | Integrator |
| S13 | start-up cells, second and third languages | zero-file start-up on hono, vite, ripgrep, clap within fresh reference median × (1 + fresh NF); Python CPU and startup improve beyond NF | I9 matched windows | Integrator |
| S14 | one-worker CPU cells | one-worker CPU on dagster, Django, pandas, fastapi within fresh reference median × (1 + fresh NF); Python CPU and startup improve beyond NF | I9 matched windows | Integrator |
| S15 | bar-cell rule, every cell | no cell worse than build 139 beyond that cell's measured noise floor: build 139 re-measured in the same window, medians of three passes, NF from a fresh reference self-window (never "+0.5%"); an expected improvement that does not show is OWED (gate-outcome.md:41-53) | `gate-window.py`, `gate-compare.py` | Integrator (join and gate) |
| S16 | per-step landing gate | n/a: this crate has no per-step point | n/a | n/a |
| S17 | Upgrade cells | Python start-up and one-worker CPU improve beyond noise, other language start-up cells hold | gate-outcome.md section 8.4 | Integrator |
| S18 | crate bench | prints the three growth measures for `lower/*`, `passes/*`, `partition/*` | `cargo bench -p idiomatic-sh-ryo-plan --bench performance` | Integrator (after .25 joins) |
| S19 | complete profile | build and run receipts identify ryo_plan; positive run samples | I12–I14 | Integrator |

## 3. Steps

1. CREATE THE CRATE

   `Cargo.toml` (moves.tsv row 1): `[dependencies]` ryo_table, ryo_tree, ryo_symbols, ryo_relations, ryo_operators,
   ryo_ryoql, ryo_measure (packages idiomatic-sh-ryo-{table,tree,symbols,relations,operators,ryoql,measure}),
   rustc-hash =2.1.3, hashbrown =0.17.1, thiserror =2.0.20, regex-automata =0.4.18 and regex-syntax =0.8.11;
   `[dev-dependencies]` divan =0.1.21; `[[bench]]`
   performance, path benches/performance.rs, harness = false. Declare no Cargo features. The src tree (sheet 5t Files; every
   `<dir>.rs` holds `mod` lines only):

   ```text
   idiomatic-sh-ryo-plan/
   ├── Cargo.toml                          # the manifest: the seven Ryo crates and five outside crates of item 1, the bench
   ├── benches/                            # benchmarks only; never built into the product
   │   └── performance.rs                  # divan: lower/*, passes/*, partition/* at N and 4N
   ├── tests/                              # integration tests that need the crate's public face only
   │   └── points.rs                       # plan_enters_every_point over a local Instruments event log
   └── src/                                # the crate's code, one folder per concept
       ├── lib.rs                          # concept mod lines and the flat pub use of the listing
       ├── lower.rs                        # mod lines of the lower concept
       ├── lower/                          # the public concept: lowering, merging, judging
       │   ├── interface.rs                # Lower contract for load, merge and validation
       │   ├── service.rs                  # LowerService<E>, new; LowerEnv (eight members); impl Lower
       │   ├── service_test.rs             # the lowering, split, merge and judge tests
       │   ├── types.rs                    # the request, plan, emit and context types, PlanLoweringError, PlanPoint (+ From)
       │   ├── constants.rs                # the capture separator "/", a constant at every caller today
       │   ├── errors.rs                   # PlanError { MissingEmit, UnknownKind, Unplanned, Refused, UnplannedPack, Admission }
       │   ├── step_nodes.rs               # mod lines of the step_nodes value
       │   ├── step_nodes/                 # the (binding, local step) to node map
       │   │   ├── value.rs                # StepNodes (private slot lists, one per binding), node
       │   │   └── value_test.rs           # step_nodes_answer_slots
       │   ├── rule_id.rs                  # mod lines of the rule_id value
       │   └── rule_id/                    # the one rule id, checked at construction
       │       ├── value.rs                # RuleId: TryFrom<WrittenText>, Display
       │       ├── value_test.rs           # blank text refused
       │       └── errors.rs               # RuleIdSchemaError { Blank }, Display and Error
       ├── expansion.rs                    # mod lines of the expansion concept
       ├── expansion/                      # crate-private: numbered, hash-consed steps and argument reading
       │   ├── interface.rs                # pub(crate) trait Expansion { expand }
       │   ├── service.rs                  # the lowering; argument reading (given, operators, filters) with its faults
       │   ├── service_test.rs             # the lowering's carried and restated rows
       │   ├── types.rs                    # SourceFrame, SharedSteps (append, finish: the one hash-consing)
       │   ├── constants.rs                # MISSING_RETURNED_STEP
       │   ├── steps.rs                    # mod lines of the steps value
       │   └── steps/                      # one pack's steps, named by the two seams
       │       ├── value.rs                # Steps (public, private fields)
       │       └── value_test.rs           # its own tests
       ├── typing.rs                       # mod lines of the typing concept
       ├── typing/                         # crate-private: each step's typed columns and the refusals that need them
       │   ├── interface.rs                # pub(crate) trait Typing { typed, contracted, emitted }
       │   ├── service.rs                  # TypingService<'c, O: OperatorCatalog>
       │   ├── service_test.rs             # judge tests for plan-owned section 7 rows
       │   ├── types.rs                    # StepColumns, TypedColumn, ColumnWords, StepLocality, WrittenStep, ContractSide, ArgumentFault, LocatedFault
       │   └── errors.rs                   # TypingError (texts verbatim); impl From<LocatedFault> for ryo_ryoql::CheckError
       ├── passes.rs                       # mod lines of the passes concept
       ├── passes/                         # the injected marking passes
       │   ├── interface.rs                # pub trait Passes { mark }
       │   ├── service.rs                  # PassesService<I>: semijoins, counts, axes with pushdown
       │   └── service_test.rs             # the carried pass tests
       ├── kind_check.rs                   # mod lines of the kind_check concept
       ├── kind_check/                     # crate-private: each rule's first unknown kind word
       │   ├── interface.rs                # pub(crate) trait KindCheck { unknown }
       │   ├── service.rs                  # binds each pattern through operators' Compare when asked, per rule
       │   ├── service_test.rs             # main's 20 kind rows restated
       │   └── types.rs                    # KindVerdict
       ├── partition.rs                    # mod lines of the partition concept
       ├── partition/                      # the injected cut
       │   ├── interface.rs                # pub trait Partition { cut }
       │   ├── service.rs                  # PartitionService<I>: build 139's cut, per rule at load; origin, native_child
       │   ├── service_test.rs             # the cut contract with its planted bugs; main's cut rows
       │   ├── types.rs                    # RuleCut, Cut, Crossing, CrossingBound, CrossingKey, KeyBytes, NodeDemand, RuleSlice, FileSlice
       │   ├── partitioned_rule.rs         # mod lines of the partitioned_rule value
       │   └── partitioned_rule/           # one rule's cut as the seam answers it
       │       ├── value.rs                # PartitionedRule (private fields), new(RuleCut, RuleSlice, scopes)
       │       └── value_test.rs           # its own tests
   ```

   No nu-hex folder; no `dyn`; every interface without default bodies.

2. MOVE THE CODE (moves.tsv, 160 rows)

   Counts: 110 rewritten (30 of them new, source `-`), 4 signature, 2 path-only, 3 restored-main, 41 left behind = 160.

   | Destination | Rows | Source -> destination | Kind | What changes |
   |---|---|---|---|---|
   | Cargo.toml, lib.rs and module files | 12 | new | 12 new | dependencies as item 1; lib.rs concept mod lines (lower, passes, partition public; expansion, typing, kind_check crate-private but for named values) |
   | lower/ | 30 | L/service.rs; L/types.rs 1-136, 162-200; L/errors.rs; Q/inbound/use_cases/typecheck/{keeper.rs; use_case.rs 134-174; errors.rs 58-65}; V/finish_plans/types.rs 22-144; V/runs/types.rs 38-42; sdk lint types.rs 21, schemas.rs 17, 29-38; X/lower.rs 76-88, 90-115, 207-249; X/check_session/refusal.rs 42; X/check_session/shared.rs 42-63; V/plan_parts/service.rs and its two tests; 8 new (interface, constants, errors, service_test, service_test from typecheck's use_case_test, rule_id/value_test, step_nodes/value, step_nodes/value_test) | 19 rewritten, 3 signature, 8 new | `lowered`, `mark_through`, `passed` fold into `Lower::lower`; `keeper` and typecheck's plan half become `judge` (no second parse); FinishPlan -> `Plan { relations, rules, unplanned, indices }`, each `PlannedRule` (+ steps: Vec<OperatorCall>, + cut, + slice); PlanLoweringError (8 cases) carried in `PlanError::Unplanned`; RuleId moves here (private field, `TryFrom<WrittenText>`), the SDK's copy folds in; `SharedPlanData`/`intern` inside lower; `query_parts` (diagnostics in recording order; producer outputs read by ordinal); `finish_plan` (a pack of one keeps its whole plan; missing emit -> `PlanError::MissingEmit`; an observing rule's pack refusal -> `PlanError::UnplannedPack`, lower.rs:100, :211-216); `ReaderPlan::append` becomes `logical`, keyed by the step alone, each given base by its `WorkerRule.given` alias, Bound.slots -> `StepNodes`; FinishPlan's relation names -> `Plan.relations: Vec<PlanRelation>`; UnknownKind text "kind `{word}` names no kind of {languages}" kept |
   | expansion/ | 19 | L/{expansion, context, filters, given, numbering, operators, readers}/*, L/shared.rs, L/fixtures.rs, L/operators/vocabulary_test.rs; Q/domain/assembling/service.rs 140-280 and constants.rs; V/finish_plans/service.rs 95-110; new interface | 16 rewritten, 1 signature, 1 path-only, 1 new | the lowering; a SourceFrame pushed per fragment instance as ryoql's linker does; argument reading (given, operators, filters) stays here with its faults (spec.md section 7, G rows); `operator_step` writes the typed `ryo_operators::OperatorCall`; hash-consed steps (numbering, SharedSteps); `inlined` (assembling's fragment checks); the fixtures' prototype passes cited by neutral names (checks/leaks.py) |
   | typing/ (and expansion/service.rs for the refusal sites) | 22 | Q/domain/lowering/errors.rs 8-243 (-> errors.rs), 244-278 (-> types.rs); Q/inbound/use_cases/typecheck/service.rs 31-86; Q/domain/planning/service.rs 76-265; Q/domain/comparing/constants.rs; the refusal sites of rendering 40-166, spanning 43-145, substituting 52-269, refusing 86-123, comparing 148-364, calling 61-435, reshaping 171-341, traversing 43-302, resolving 32-369, joining 150-344, combining 34-139, iterating 59-104 (-> typing/service.rs and expansion/service.rs); 3 new (interface, service, service_test) | 19 rewritten, 3 new | LoweringError's 26 kept texts verbatim -> one `TypingError`; ArgumentFault's 25 reasons a payload; `unresolved` -> `impl From<LocatedFault> for ryo_ryoql::CheckError`; `scope_of` -> `StepLocality { PerFile, AfterFiles }`; `article`; StepColumns typed once per numbered step; T rows decided in typing, argument rows in expansion; run by `judge` only (spec.md section 10 row 9) |
   | passes/ | 11 | L/{axes, counts, semijoins, joins}/service.rs, joins/constants.rs, L/pushdown.rs; axes, counts, semijoins, joins service_test.rs; new interface | 10 rewritten, 1 new | semijoins, counts, axes with pushdown, build 139's `mark_through`; pushdown writes into operators' `SelectArguments`; joins' constants become private consts of the service |
   | kind_check/ | 6 | Q/domain/kind_check/service.rs 1-114, 115-136, 137-146; X/check_session/kinds.rs; f4ae3bd802 execution_domain kind_check/service_test.rs; new interface | 4 rewritten, 1 restored-main, 1 new | `asked` over each rule's steps; `names_kind` through operators' `Compare::bind/holds` handed in (no MatchingUseCaseImpl); `unknown_word`, `unknown_message` -> `KindVerdict`; kinds::unknown inside lower, each pattern bound when asked, per rule; main's 20 kind rows restated |
   | partition/ | 17 | X/lower.rs 120-205; X/finish/partition.rs 1-35, 36-53, 54-525; X/finish/session/demand.rs 11-92, 93-139, 140-180, 181-190, 191-298 (`origin`), 299-357, 358-407, 485-495 (`native_child`), 541-598 (the per-file reads 408-540 go to application/execute); X/check_session/replay/batch.rs 149-204; f4ae3bd802 query_language cutting and planning service_test.rs; new interface, service_test | 13 rewritten, 2 restored-main, 2 new | `query_batch`'s split (reach walk and renumbering, 175-204); with_file_slice -> `PlannedRule.slice`; Partition -> `Cut { steps, crossing (sorted by step), emit }`, `Crossing`; the node demand decided at load (`CrossingBound`, `NodeDemand`); the admission's three outcomes -> `RuleCut::{ProjectOnly, FileLocal, Split(Cut)}`; computed once per rule at load; main's 6 cut and 2 planning rows restated |
   | outside the crate | 2 | crates/ryo/tastemaker/rules/fact-reads-through-lookup/** (path-only, stays as it is); row 108 (new) -> crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src/bind/ (programs owns the binding code, M8: programs' builder moves it) | 1 path-only, 1 new | nothing for you to write in programs |

   Of 160 rows, 119 assign a destination and 41 record code left behind.

   | Left behind | Rows | Why |
   |---|---|---|
   | L's module files (plan_lowering.rs, axes.rs, context.rs, counts.rs, expansion.rs, filters.rs, given.rs, joins.rs, numbering.rs, operators.rs, readers.rs, semijoins.rs) | 12 | the new tree's module files are written new |
   | X/lower.rs 56-73 (ReadPack, Producer, Observation) | 1 | replaced by `LowerRequest`, `ObservationProducer`; the rest of lower.rs (PackTexts) is ryoql's row |
   | V/plan_parts.rs | 1 | values' module file; values dissolves |
   | V/query_plans.rs, query_plans/types.rs (`Emit`) | 2 | no caller outside values; the plan's emit is `RuleEmit` |
   | V/plan_parts/types.rs line gaps (LiteralText, TableKey, CapturePattern, RepeatedRows, StepId, ParameterId, FlagState, Input, Side, Direction, JoinColumn, ReachLookup, PlanComparison, ComparisonOrigin, ComparisonOriginId, Operand, Applied, QueryLiteral, Heading, Inputs, InputCount, TreeLookupKey, Family, RowWidth, FixedPrefix) | 25 | values' query-plan words: defined anew where named (LiteralText operators/api.txt:271, FlagState lint/api.txt:49, Heading lint/api.txt:103) or not carried |

   Not here either: the 18 older-lowering modules are domain/ryoql's left-behind rows; FinishStep and the argument types
   are domain/operators'; finish_plans/types.rs 145-159 (UnplannedReason) is not carried; check_session/shared.rs 1-41,
   64-84 are execute's (the binding at open).

3. MATCH THE INTERFACE (api.txt, all exports)

   Compare every listed definition, field, variant, method, implementation and re-export.

   | Group | Items |
   |---|---|
   | Use case | `Lower` (lower, logical, judge), `Send + Sync` |
   | Injected seams (named for their dirs) | `Passes` (mark, over `&mut Steps`), `Partition` (cut, over `&Steps` and a `RuleOrdinal`); the values `Steps` (private fields: every fact the cut reads, spec.md 5.2), `PartitionedRule` (private fields, `new(RuleCut, RuleSlice, scopes)`) |
   | Types | LowerRequest, PackPrograms, PackRule, RuleContext, ContextObservation, ContextTable, ContextEntry, ContextValue, DeclaredShape, ObservationProducer, RuleRole, RuleId, RuleIdSchemaError, Plan, PlanRelation, RelationSource, WorkerRule, BindingNumber, BindingSlice, GivenBase, BaseAlias, PlannedRule, UnplannedRule, UnplannedPack, UnplannedLine, PackAlias, RuleEmit, PlanEmit, EmitSubject, JudgedQuery, UnknownKind, WrittenText, PlanError (Clone, Debug, Display), PlanLoweringError, StepNodes; the cut: BaseUse, RuleCut, Cut, Crossing, CrossingBound, CrossingKey, KeyBytes, NodeDemand, RuleSlice, FileSlice |
   | Points | Private `PlanPoint` (12 variants, lower/types.rs) and `impl From<PlanPoint> for ryo_measure::instruments::types::PointName` |
   | Ports | none |
   | Factories (not a contract) | `LowerService<E>` + `new(E::Compare, E::Catalog, E::Description, E::Terms, E::Operators, E::Passes, E::Partition, E::Instruments)`, `LowerEnv` with its eight members; `PassesService<I>` + `new(I)`; `PartitionService<I>` + `new(I)` |
   | Must not be public (NO LONGER PUBLIC gives each reason) | Expansion, Typing, KindCheck and their services; SharedSteps, SourceFrame, StepColumns, TypingError, ArgumentFault, LocatedFault, KindVerdict, PlanningStage; build 139's `plan_lowering::{lowered, mark_through, passed}`, FinishPlan, `kind_check::{asked, unknown_word, unknown_message}`; the executor's partition and demand functions; test code is private |

   How the service runs (build 139's mechanism, moved):

   1. `Lower::lower`, for each compatible catalog group: expansion, passes (with `Observed` rules' emits left out of
      the marks, as the retain at lower.rs:218); then it splits each emitting rule's plan (in a pack of several
      emitting rules, the steps its emit reaches, renumbered from 0 in step order through SharedSteps,
      lower.rs:175-204; in a pack of one, the whole plan, lower.rs:207-249); then the kind check and the partition
      per rule over its own steps, the cut reading the facts `Steps` carries (spec.md 5.2). No typed check runs
      (spec.md section 10 row 9). Literals are interned across the packs through one SharedPlanData. Each relation
      input is a `PlanRelation`.
   2. Programs calls `logical` per rule at load and once per call for each compatible load and target on the owner
      before workers start.
      Each WorkerRule identifies its load rule and its distinct binding. Iterate the selected rules' own steps,
      declaring
      only reached inputs. Rewrite each given Base operand to PlanInput::Supplied at its call-wide alias address before
      hash-consing. Declare that address with the base shape once. Execute reads the host table or layout part at
      that address.
      For an active BindingSlice::FileSlice take FileSlice.steps, otherwise take PlannedRule.scopes[step]. Merge equal
      steps after remapping operands. Any per-file use makes the shared node per-file. Move StepNodes into the
      continuation
      alongside the borrowed program. Programs retains it with the prepared result indexed by binding and local step.

      Catalog::tree_reading identifies eligible Nodes, Edges, Places and TokenLinks. Project their native schema to the
      reached base shape by column ordinal. Keep RelationInput for ordinary fill when the file supplies a reader
      override
      or token order is unavailable for TokenLinks. Places orders id,file,span,start-line,end-line,start-byte,end-byte,
      start-column,end-column. TokenLinks orders source,target,link-kind,file,span in provider link order.
      Declare hosted, observation and declared sources at their corresponding PlanInput addresses. For each crossing
      declare its frontier place with its saved intermediate output shape. Call subject(node, crossing.subject) before
      prepare. At load, resolve the written PlanEmit.subject in the emit step’s output shape and store the ordinal
      in PlanEmit.subject_column. Keep the written subject for its existing readers. Both logical builds call
      emit(dense_ordinal, mapped_node, emit.subject_column), including for emits with no crossing.
   3. `Lower::judge` runs typing on the one lowering: StepColumns once per numbered step; TypingError one enum (texts
      verbatim, spec.md section 7); ArgumentFault a payload in typing/types.rs; LocatedFault local, for the orphan
      rule; the order of spec.md section 7. Argument reading (given, operators, filters) stays in expansion with its
      faults. The cut matches the typed OperatorCall variants it needs: select, axis, antijoin, the joins (decision 6).

Group rules by compatible module catalog. PackRule.ordinal is assigned before grouping and refusal.
Read each consumer’s tables and observations from its own PackRule.context. Expand producers before their observers.
Resolve (original producer ordinal, written output) in the same lowering. Share equal output steps once.
As each successful plan is appended, insert its position in Plan.indices. Resolve each selected rule by one lookup.
For logical.emit and rule_demands use the binding’s dense index in attempted slice order, zero for a single rule.
Keep WorkerRule.rule as load identity and WorkerRule.binding as map key. The caller retains binding order.
Original catalog inputs carry canonical relation and Catalog::number_of slot on PlanInput::Catalog or TreeInput.
Read catalog.columns in its borrowed declaration order. Retain ordinary scopes for every step, including ProjectOnly.
Normalize crossing columns across the entire shape in ordinal order, dropping only explicit false mask bits.
emitted(step) includes emits with readers. emit(rule) lends its written emit. bases(step) lends direct base occurrences
in written operand order, including catalog scope and node extent, hosted file columns, declarations and observations.

Before marking, LowerService computes reader adjacency from its injected OperatorCatalog::inputs over each typed
call. Save written_inputs before ordering operands by field. Steps lends calls(), readers(step) and shape(step).
A pass reads Select's shared items through items() and its predicate through expression(); the kind walk and cut use
the same readers. replace(step,call,inputs) preserves the output shape and updates both ends of changed edges before
the next pass. A replacement pass and cut can therefore inspect the actual graph.

A failed OperatorCatalog::shape at the admission schema request records UnplannedRule with PlanError::Admission,
preserving the OperatorFault, its shape and step/source context even with zero files. Programs retains other results
and maps this one to RuleRefusal::Plan. Lint validates only a refused rule to obtain its message (D3).
Judge resolves checked.named with every declared column kind including Span, takes kind attribution from root/linked
and retains the nested fragment trace and enclosing call span. Judge uses Description::vocabulary_of on the column;
for Closed(block), Terms::words_of and owner_of supply the ordered choices and owner. Use the projected column name
and article(column) for UnknownWord. Parse literal regexes only in judge, using regex-automata syntax and names_capture
over regex-syntax HIR. Record the first plan-only fault but continue independent typed checks. Return the first typed
refusal across statements before a saved planning failure, missing emit or unknown kind. Successful headings include
non-key projected columns in order even with zero rows.

Only catalog Nodes carry linked syntax kinds. Check equality, inequality and membership asks by exact word.
Bind GlobAny, Matches, StartsWith and EndsWith once per pattern ask and test the result against each kind.
An invalid pattern matches no kind. Preserve asked order within the rule and keep no matcher across rules.

Lower observers with their batch and read each producer output by ordinal from that lowering. Roll back a deferred
observer's tentative steps and retry it after recording the producers. Ignore failed producer outputs when a sibling
survives; no surviving output gives UnknownStep. Format unplanned lines in recording order with the query and
first-seen producer aliases. A single NotGiven retains the query wording.
4. WIRE ITS DEPENDENCIES

   | Constructor | Takes | Composed by |
   |---|---|---|
   | `LowerService::<E>::new(E::Compare, E::Catalog, E::Description, E::Terms, E::Operators, E::Passes, E::Partition, E::Instruments)` where `E: LowerEnv` | operators' comparisons (`ryo_operators::Compare + Send + Sync`); relations' catalog (`ryo_relations::Catalog + Send + Sync`); operators' catalog (`ryo_operators::OperatorCatalog + Send + Sync`); the passes (`ryo_plan::passes::interface::Passes`); the cut (`ryo_plan::partition::interface::Partition`); the adapter (`ryo_measure::instruments::interface::Instruments`) | edges/cli (`resources::run`), edges/sdk (`Linter::new`, `query::run`) compositions; handed to programs and validate |
   | `PassesService::new(I)` | the adapter | the same edges, passed in as `E::Passes` |
   | `PartitionService::new(I)` | the adapter | the same edges, passed in as `E::Partition` |

   All generic, no `dyn`. `LowerEnv` sits in lower/service.rs (form B, eight members); `PassesService<I>`,
   `PartitionService<I>` are form A.

   | Never built or reached for by the crate | Instead |
   |---|---|
   | a `PassesService` or `PartitionService` inside LowerService | both come through `new` |
   | a comparison, catalog or operator catalog of its own; another crate's service (no `MatchingUseCaseImpl`) | `E::Compare`, `E::Catalog`, `E::Description`, `E::Terms`, `E::Operators` |
   | a run or `exec.schema` to compute the cut; a per-call read added to operators for the cut | `OperatorCatalog::shape` |
   | a store, scheduler or cache; a clock, allocator counter or span; a measuring adapter or tool; a global, static or singleton | `E::Instruments` (PATTERN.md section 7; `checks/check-di.py`, nothing excused) |

   No flags: no Cargo features; no environment read; no mode or boolean argument that
   picks an algorithm; no cfg switch (cfg(test) only). Build 139 had no flag in this code (no `env::var`, no feature in
   plan_lowering, X/lower.rs, X/finish/partition.rs, X/finish/session/demand.rs, X/check_session/{kinds, shared,
   replay/batch}.rs). spec.md section 9: D8 requires a featureless manifest. The capture
   separator, today an `Option<&str>` threaded through query_parts/finish_plan, is the constant "/" in
   lower/constants.rs. Swappable parts instead: the passes and the cut. Measuring: 12 points through the injected
   adapter, none inside a per-element loop; default compositions pass `ryo_measure::InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 182 rows)

   Keep each service’s behavior tests in its private service_test.rs. Supply imported traits with local mocks,
   including Instruments. The Off adapter in the profiling item is for benchmark and product images.

   All 182 rows belong to plan: 114 restated and 68 new. Supply checked inputs directly.

   | What it proves | Tests in tests.tsv | Kind |
   |---|---|---|
   | The passes mark as today | axes, counts, semijoins, joins 4 rows | carried |
   | Every operator lowers and back | `every_operation_the_plan_that_runs_lowers_is_known_to_the_ch..` | restated |
   | judge answers today's steps | typecheck's 3 success rows; the 14, 7 and 3 `succeeds` rows of the moved files | restated |
   | Kind check | main's 20 kind rows against `Plan.unplanned` and `judge` | restated |
   | The cut, main's rows | 6 cut rows, 2 planning rows; `cutting::*` 3; `rewrites::*` 7 | restated |
   | The older lowering's refusal rows, against judge | the 19 case files: assembling, calling, combining, comparing, idioms, iterating, joining, planning, refusing, refusing/file_key_test, refusing/vertices_test, rendering, reshaping, resolving, rewriting, selecting, spanning, substituting, traversing; old-Operation rows dropped | restated |
   | Refusal ownership | Judge covers the plan-owned refusal rows; front-end rows 19, 20 and 26 belong to ryoql. | new |
   | judge's shape | `judge_order`, `judge_headings`, `shared_step_typed_once`, `lower_and_judge_refuse_alike`, `judge_with_observations` | new |
   | Historical answers | `judge_preserves_located_refusals`, `judge_preserves_projected_headings_and_side_refusals` | new |
   | The cut | `rule_cut_three_cases`, `cut_contract` with its planted bugs | new |
   | One lowering per compatible catalog group, split per rule (M9) | `split_per_query`, `literal_interning`, `observed_role_marks`, `lower_once_per_catalog_group`, `step_numbers_map_to_nodes`, `observing_pack_refusal` | new |
   | The call-wide merge | `logical_merges_equal_steps`, `step_nodes_answer_slots`, `given_bases_merge_by_alias` | new |
   | Driven through fakes | `lower_through_fakes`, `noop_passes_leave_probe_unmarked`, `fixture_partition_is_carried` | new |
   | Private service tests | `lower_maps_nodes_and_judges`, `mark_preserves_a_read_emit`, `cut_distinguishes_base_scope`; exercise the corresponding plan service with local mocks | new |
   | Logical schema | `plan_exposes_logical_columns`; B2 checks the public listing | new |
   | Historical judge cases | 73 named group/case rows retain their source input and Expect on local checked inputs | restated |
   | Cross-file cases | Ten cutting/rewrites cases go to plan; project owns lineage::succeeds. | restated |
   | Measuring | `plan_enters_every_point` (95, tests/points.rs), `lower_enters_its_points` | new |

   No allocation or crossing test: every call is per request, per query or (logical) per call for each compatible load
   and target, and the
   table
   types named are load-time data (sheet 9).

6. PROFILE
   MAY IMPORT: table, tree, symbols, relations, operators, ryoql, measure; dev: divan
   TAKES INSTRUMENTS: `LowerService::new`, `PassesService::new`, `PartitionService::new`: each
      `I: ryo_measure::instruments::interface::Instruments` (generic, never dyn), or `E::Instruments` of its
      environment;
      the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate images)
   POINTS: `plan.lower` (`Lower`, Lower::lower); `plan.lower.pack` (`LowerPack`, one compatible catalog group);
      `plan.expansion` (`Expansion`); `plan.typing` (`Typing`); `plan.passes.uses` (`PassUses`, in PassesService before
      the passes); `plan.passes.semijoins` (`PassSemijoins`); `plan.passes.counts` (`PassCounts`); `plan.passes.axes`
      (`PassAxes`); `plan.partition` (`Partition`, in PartitionService, one rule's cut); `plan.kind_check`
      (`KindCheck`);
      `plan.logical` (`Logical`, Lower::logical); `plan.judge` (`Judge`, Lower::judge)
   NOT MEASURED AT A POINT: each place below is per element; measured out of process by crate
      Step numbering (hash-consing one step): none: per-element
      A column's use, asked per step and column: none: per-element
      One word against the vocabularies: none: per-element
      One step appended to the merged program: none: per-element
   SWAPPABLE PARTS: The marking passes (semijoins, counts, axes with pushdown) -> trait
      `ryo_plan::passes::interface::Passes`, through `LowerEnv::Passes`; `PassesService::new(I)` is build 139's passes;
      The cut: each rule's file and cross-file split, crossings, slice -> trait
      `ryo_plan::partition::interface::Partition`,
      through `LowerEnv::Partition`; `PartitionService::new(I)` is build 139's cut
   OWNS: none. P38 covers plan. Benchmarks owns the per-rule compile and case times in bench-verify.
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public `new` with
      `ryo_measure::instruments::service::off()` and bench-local inputs: `lower/*`, `passes/*`, `partition/*`, each at N and 4N printing
      ns-per-element, ns-per-element-4n, growth-percent. Benchmark LowerService::lower(request),
      logical(plan, bindings, continuation) and judge(checked, kinds) on N and 4N rules or steps.
      PassesService::mark(&mut steps(n)) and PartitionService::cut(&steps(n), first_rule) exercise actual graph shapes.
      The bench target includes src/lib.rs at its root to use crate-private step construction in setup.
      Keep its chain builder private to benches/performance.rs. Give each timed mark a fresh chain.
      Each uses the public constructor and ryo_measure::instruments::service::off(). Compare both sizes against their keyed locks.
   LANDING GATE: none (no per-step point)
   DONE WHEN: I11, I12, I13, I14, I16

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf-gains.tsv row) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | 1: one front end; partition indexes closed readers once (start-up 341.3 -> 317.9 ms) | partition/service.rs, per rule over its own plan, inside lower | `Lower::lower` takes every pack in one call; `PlannedRule.steps`; `Partition::cut` |
   | 7: file-local rules leave the cross-file phase (dagster 26.127 -> 22.124 CPU-s, 1,245.4 -> 477.0 MiB) | partition/ | `PlannedRule.cut`: `RuleCut::FileLocal`, `ProjectOnly`, `Split(Cut)`; `Crossing.columns`, `keys` |
   | 8: each pack lowered once, each rule its renumbered subset (888 -> 586 M instructions) | lower/service.rs, partition/service.rs | `lower(LowerRequest { packs, .. })` once per load; `PlannedRule.steps` |
   | 16: pushdown always runs (23.887 -> 23.267) | passes/service.rs (Axes stage) | `Passes::mark`; operators' `SelectArguments` |
   | 20: the call-wide merge through SharedSteps, keyed by the step alone (64.064 -> 52.952 CPU-s) | lower/service.rs `logical` | `Lower::logical(plan, rules, then)`, `WorkerRule.given`, `StepNodes` |
   | 23: closed capture by subject (project 29.306 -> 3.565) | partition/types.rs | `Crossing.subject: ryo_operators::SubjectScope` |
   | 35: node identity of the merged program (django 11.60 -> 9.10) | lower/step_nodes | `StepNodes`, shared `StepSummary` per node |
   | 40: in process, no encoded pack (8.0 -> 0.093 CPU-s) | lower/ | no encoded or precompiled pack in any signature |
   | (not in the TSV) literal rows, predicates, projections interned (ec4081a6bf, ba2550e397, f0b9db3b86, 71c6843dc0) | lower/service.rs (SharedPlanData) | one Arc per equal literal |

   Lost: 27 (per-node anchoring), 46 (crates/engine). Parked: 53 (reads `RuleCut::FileLocal`; no room asked of this
   crate).

   | Mechanism it must not change (mechanisms.md) | What it means here |
   |---|---|
   | M9 | each compatible catalog group lowered once, split per rule; the merge only in `logical`, per call for each compatible load and target |
   | M11 | Lower observers in the same batch and read producers by ordinal (upgrade 2) |
   | M48 | One admission per call using load-time shapes (upgrade 3) |
   | owner D3 (spec.md section 10 row 9) | a lint load only lowers; the typed checks run in `judge`, which lint asks only for a rule lowering refused, as build 139 |

   | Criterion | Command | Workload | Who |
   |---|---|---|---|
   | G1 crate and total | `PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 one-engine/scripts/price-root-split.py "$PRICE_COMPARE_TAG"` after `price-line-run.py` wrote the tag | fastapi, dagster, hono, ripgrep, root; the "lower" bucket matches ryo_plan and ryo_ryoql separately | Integrator |
   | Upgrades 2 and 3 | gate-outcome.md section 8.4 | fastapi one-worker lowering/admission 1,470,823,231 → 544,088,380 Ir; zero-file 2,934,340,297 → 700,471,502 Ir, expansions 594,731 → 272,001; remove 64 ms producer re-lowering and 19 ms empty epoch. Pack target 71.9–74.1 ms. Record the remainder of 103 ms typing and the split share of 282,041 append calls separately | Integrator |
   | G3 | `price-malloc-calls.py "$PRICE_COMPARE_TAG" $p` | the same five, the same traces | Integrator |
   | G2 peak, start-up, one-worker CPU | `images.sh` then window-nine three times | the nine benches, build 139 in the same window | Integrator |
   | Crate bench and profile | `cargo bench`, `benchmark-collector profile`, `profiling.py` | private benchmark inputs at N and 4N | Integrator |

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | The crate's own `benches/performance.rs` (divan) | `lower/*`, `passes/*`, `partition/*` grow linearly; Asymptote `performance/plan` lock entries | `cargo bench -p idiomatic-sh-ryo-plan --bench performance -- --sample-count 3` | exits 0, prints ns-per-element, ns-per-element-4n, growth-percent per bench | Integrator |
   | Linter parity (Ruff 12,770 of 13,167, Oxlint 2,644 of 2,687, Clippy 1,015 of 1,015) | lowering, typing and the cut keep every rule's findings | `ONE_PATH_IMAGES=/workspaces/idiomatic-target/plan-landing-images TIP_TREE=$(git rev-parse --show-toplevel) TIP_PYTHON_PACK=$(git rev-parse --show-toplevel)/crates/ryo/crates/languages/idiomatic-sh-ryo-python/benchmarks/linters/ruff python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/three-scores.py gate$(git rev-parse --short=9 HEAD)` (benchmarks/brief.md item 7) | prints `SCORES ruff 12770 of 13167 \| oxlint 2644 of 2687 \| clippy 1015 of 1015` | Integrator (once benchmarks joins) |
   | Per-rule compile and case times (P38, `bench-verify`) | `compile-ms`, `max-case-ms`, `total-ms` (Asymptote 1,742, 1,745, 1,744 entries) through `verify_cases` (benchmarks/sheet.md:518-520) | the benchmarks crate's `benchmark-collector bench` line (benchmarks/brief.md item 7) | each exits 0 with build 139's PASS, FAIL, DEFERRED counts | Integrator |
   | 12-workload findings check | findings identical to build 139 | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)` | every step PASS, exit 0 | Integrator (from the first layer that builds an image) |
   | Historical judge answers | headings and located refusals on local checked inputs | I4 and I5 | plan tests pass | Builder |
   | Bar-table windows (window-nine) | start-up for all three languages; one-worker CPU; dagster and fastapi peak | the images.sh + window-nine line of item 9 | each cell at build 139 or better against the matched fresh floor | Integrator |
   | Price line by crate | G1: ryo_plan and the total | the PRICE_BY_CRATE loop of item 9 | within +0.2%, no BREACH | Integrator |
   | Allocator calls | G3 | the price-malloc-calls loop of item 9 | within +0.5% | Integrator |
   | Allocation / crossing tests | none: no per-file, per-row or per-cell call (sheet 9) | n/a | n/a | n/a |

   No benchmark names a plan item (sheet 8); the lint images measure it end to end (lowering is 95 to 98 ms of the
   first language's start-up).

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-plan` | spec idiomatic.arch/crate, at crates/domain/idiomatic-sh-ryo-plan |
   | `domain-plan` | spec idiomatic.arch/domain |
   | `internal-package-allowlist` | this Cargo.toml: table, tree (idiomatic-sh-ryo-tree), symbols, relations, operators, ryoql, measure |
   | `fact-reads-through-lookup` | line 70 re-pointed to crates/domain/idiomatic-sh-ryo-plan/src/** |
   | `relation-columns-by-name` | line 74 |
   | `static-domain-interfaces` | no `dyn` domain interface |
   | `env-beside-struct` | LowerEnv in lower/service.rs |
   | `no-cell-copies` | the rule as drafted (tm-entries.md 6a) |
   | `crate-layers` | plan above ryoql, below programs |
   | `test-only-features` | empty feature list |
   | the domain spec's rules | `no-default-trait-methods`, `service-shape`, `part-module` (a `<concept>.rs` holds only `mod` lines), `root-declares`, `no-hex-folders`, `domain-dependencies`, `io-at-boundary`, `orphan-rust-files` |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` | tm-entries.md section 10c |

## 4. Checklist

| Line | This crate's pass condition | How to verify | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, then NO LONGER PUBLIC | api.txt section headings | Builder |
| A2 | one trait per concept, each method covered by local service tests | `Lower` (lower, logical, judge); `Passes`, `Partition` named for their dirs (api.txt, USE CASES) | Builder |
| A3 | each port declared by the crate that uses it | plan owns both consumed seams in USE CASES; PORTS is empty | Builder |
| A4 | an implementer has everything public | `Steps`, `PartitionedRule` public (api.txt, USE CASES); an outside pass reads calls and replaces a mark; an outside partition reads readers and shape and returns a cut through `PartitionedRule::new` (spec.md 5.2; fit.rs `TallyPasses`, `FixedCut`); the real ones are this crate's services | Builder |
| A5 | everything else private, with a reason | NO LONGER PUBLIC items are `pub(crate)` or gone (item 3) | Builder |
| A6 | one factory per adapter; only edges call factories | one `new` per service (api.txt, FACTORIES) | Builder |
| A7 | built API equals api.txt | `cargo public-api` + `listing-diff.py ryo_plan` prints nothing | Builder |
| B1 | no public Option | `python3 C/checks/check-plain.py C` | Builder |
| B2 | no bare primitives | the same script | Builder |
| B3 | one definition per concept | `python3 C/checks/check-types.py C`; RuleId one definition (the SDK's folded) | Builder |
| B4 | enums list variants, structs fields | built listing equals api.txt | Builder |
| B5 | no layout word in a signature | `CrossingBound`, `ContextEntry` (no rows); `Crossing.columns` a column set | Builder |
| C1 | long-lived deps injected once through `new` | item 4: the passes, the cut and the adapter through `new` | Builder |
| C2 | no store in a method | `python3 C/checks/check-di.py C` | Builder |
| C3 | methods take only what they act on | `lower(LowerRequest)`, `logical(&Plan, &[WorkerRule], then)`, `judge(&CheckedQuery, &KindVocabularies)` | Builder |
| C4 | injected types generic; one env trait | `LowerEnv` (form B, eight members, api.txt, FACTORIES); PassesService<I>, PartitionService<I> form A | Builder |
| C5 | no `dyn` on a domain trait | `git grep -n 'dyn ' -- src` prints nothing | Builder |
| C6 | only edges name concrete implementations | services named only by the edges' compositions | Builder |
| C7 | fixtures implement each interface; a test drives the crate through fakes | `lower_through_fakes`, `noop_passes_leave_probe_unmarked`, `fixture_partition_is_carried` | Builder |
| D1 | spec matches namespace | `domain-plan` = idiomatic.arch/domain | Integrator (tm check) |
| D2 | files are concept dir + primitive | `python3 C/checks/check-files.py C`; your tree equals item 1 | Builder |
| D3 | behaviour is one trait in interface.rs, impl in service.rs, no I/O | each concept dir of item 1 | Builder |
| D4 | no file over the length rule; no catch-all names | Tastemaker | Integrator (tm check) |
| D5 | imports only allowed; IMPORTS = MAY IMPORT | the `cargo tree` line of item 9; `check-graph.py` | Integrator |
| E1 | no open tm-entries.md section 5.15 row | V5, V19, V36, V44, V73, V76 FIXED | Builder |
| E2 | crate-plan and its spec entry at the new path | tm-entries.md:132-133 | Builder |
| E3 | rules with old paths re-pointed | fact-reads-through-lookup (70), relation-columns-by-name (74) | Integrator (tm check) |
| E4 | new rules drafted | static-domain-interfaces, env-beside-struct, no-cell-copies (tm-entries.md 5c, 5d, 6a) | Builder |
| F1 | every live gain names a listing item | item 7 table | Builder |
| F2 | hot data stays in the store | n/a: the table types named are load-time data; no cell is read here | n/a |
| F3 | allocation and crossing tests where hot data is touched | n/a: no per-file, per-row or per-cell call (sheet 9) | n/a |
| F4 | gate cells, bar-cell rule, G1, improvements stated | section 2 and item 7 | Builder |
| G1 | every benchmark reaching this crate still builds and measures the same | item 7; sheet 8 | Integrator |
| G2 | stderr keys and tracing events still produced | n/a: no stderr key or event of its own (sheet 8) | n/a |
| H1 | Owns is one thing | one value, the plan (sheet section 1) | Builder |
| H2 | each lever changeable inside the crate | L4, L5, L16, L29(b), L36 ONE-CRATE (levers.md:49-50, 61, 74, 81); L16 and L36 through the seams | Builder |
| H3 | featureless manifest; private service tests and local doubles | inspect imports, dev dependencies, fit.rs and the own-package all-target build | Builder |
| H4 | public surface has a consumer or belongs to its signature | sheet 5t consumer inventory, B2 normalized listing and private service tests | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 C/checks/check-workorders.py C` | Builder |
| I2 | moves.tsv covers every file | `coverage.py`; 160 rows accounted for in item 2 | Builder |
| I3 | tests.tsv carries every old test or says why | item 5 (182 rows); main's optimizer tests recorded as not carried (decision 5) | Builder |
| I4 | every DONE WHEN command runs as written | section 5: values, not prose; result after each | Builder |
| I5 | contracts compile together | stub workspace 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `check-quotes.py` | Builder |
| J2 | no trait without a fate | `check-ledger.py` | Builder |
| J3 | spec matches the listing | spec.md 5.3: eight-member LowerEnv, the two seams, PlanPoint | Builder |
| K1 | dataflow.dot nodes and edges match | `LowerService::new`, `PartitionService::new`, `PassesService::new` in ryo_plan::{lower,partition,passes}::service respectively each built by the edges | Builder |
| K2 | dataflow.py passes | `python3 C/checks/dataflow.py` | Builder |
| K3 | composition probe type-checks | locked workspace and composition probe, BUILD.md step 3.3 | Builder |
| K4 | adapter fit | compile fit.rs with B1; run its corresponding behavior cases with I1 | Builder and integrator |
| L1 | no language concept | `leaks.py`; the kinded relations are the catalog's (checks/leaks.py) | Builder |
| L2 | no linter or benchmark rule concept | `leaks.py`; the fixtures' passes cited by neutral names (checks/leaks.py) | Builder |
| L3 | relations and words come from a language | kinds through `KindVocabularies`, relations through `LowerEnv::Catalog` | Builder |
| L4 | no benchmark pack read | `leaks.py`, `check-graph.py` | Builder |
| M1 | new semantic families need no contract change | relations and kinds through catalogs | Builder |
| M2 | nothing assumes a parser-filled relation | typing reads the catalog's shapes | Builder |
| M3 | repository-wide answers reach rules | `RuleCut` keeps project-only and cross-file rules | Builder |
| M4 | a whole-program phase could be added | `lower` (per call) and `logical` (per call for each compatible load and target) are separate calls | Builder |
| M5 | nothing semantic folded or dropped | typing refusals kept verbatim | Builder |
| N1 | wall time | crate profile `P1-wall` | Integrator |
| N2 | CPU time | crate profile `P2-cpu`; the one-worker CPU cells | Integrator |
| N3 | phase clocks | n/a: plan owns no printed phase clock | n/a |
| N4 | start-up keys | n/a: does not own start-up | n/a |
| N5 | warm and one edit | n/a: not owned here | n/a |
| N6 | CPU samples | `P6-samples` for ryo_plan is positive in each exercising image, backed by attributed stacks | Integrator |
| N7 | off-CPU per point | clock rows carry `off_cpu_ns` | Integrator |
| N8 | call time per point | clock rows carry `calls cpu_ns self_cpu_ns wall_ns` | Integrator |
| N9 | latency distribution | clock rows carry `p50_ns p90_ns p99_ns max_ns` | Integrator |
| N10 | thread utilisation | n/a: runs no workers | n/a |
| N11 | start-up by crate | `P12-startup-ir` lists ryo_plan | Integrator |
| N12 | instructions, G1 +0.2%, PRICE_BY_CRATE command | the PRICE_BY_CRATE loop of section 5 | Integrator |
| N13 | inclusive instructions and calls | `P14-inclusive`; counts rows carry `calls` | Integrator |
| N14 | cache misses | `P15-cache-misses` | Integrator |
| N15 | branch mispredictions | `P16-branch-misses` | Integrator |
| N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
| N17 | peak RSS | `P18-peak-rss` | Integrator |
| N18 | peak heap | `P19-peak-heap`; the dagster and fastapi peak cells | Integrator |
| N19 | heap at peak by crate | `P20-heap-at-peak` | Integrator |
| N20 | allocator calls, G3 | `P21-alloc-calls`; allocations rows carry `allocs`; the malloc loop of section 5 | Integrator |
| N21 | allocated bytes | `P22-alloc-bytes`; rows carry `alloc_bytes` | Integrator |
| N22 | allocations independent of N | n/a: not on the per-file path | n/a |
| N23 | cell crossings | n/a: touches no cell | n/a |
| N24 | retained bytes | n/a: keeps nothing past the run | n/a |
| N25 | page faults | the crate's profile reports them | Integrator |
| N26 | context switches | the crate's profile reports them | Integrator |
| N27 | CPU migrations | the crate's profile reports them | Integrator |
| N28 | system calls by crate | `P29-syscalls`: 0 (domain) | Integrator |
| N29 | file bytes by crate | `P30-io-bytes`: 0 (no I/O) | Integrator |
| N30 | kept-store size | n/a: keeps no records | n/a |
| N31 | session counters | n/a: feeds no CHECK_SESSION key | n/a |
| N32 | node counters | n/a: counts no node runs | n/a |
| N33 | rows in and out | `plan.lower` rules in and out, `plan.expansion` steps out, `plan.logical` rules in, nodes out | Integrator |
| N34 | outcomes | each emitting rule at Lower and each judgment at Judge calls Instruments::outcome with ACCEPTED or REFUSED; verify both exact counts in counts rows | Integrator |
| N35 | growth at N and 4N | BENCH line of item 6 | Integrator |
| N36 | micro-bench of every use case through public `new` with `ryo_measure::instruments::service::off()` | `lower/*`, `passes/*`, `partition/*` | Integrator |
| N37 | per-rule compile and case times | `compile-ms`, `max-case-ms`, `total-ms` still run (item 7) | Integrator |
| N38 | binary size by crate | `P39-binary-bytes` in build-profile for every linking image, with image identity | Integrator |
| N39 | compile time by crate | `P40-compile-s` for the actual compilation unit in build-profile | Integrator |
| N40 | tool: clock | clock row per point in the metered run; none with InstrumentsOff | Integrator |
| N41 | tool: allocations | allocations row per point | Integrator |
| N42 | tool: counts | counts row per point; `plan_enters_every_point` passes | Builder (test), Integrator (run) |
| N43 | tool: trace | a trace span per point | Integrator |
| N44 | tool: instructions | Callgrind trace at the points holds only them | Integrator |
| N45 | tool: samples | point markers in the perf run | Integrator |
| N46 | tool: heap | heap row per point | Integrator |
| N47 | tool: hardware | hardware row or `unsupported` | Integrator |
| N48 | run counters only through the adapter | n/a: reads no run counter | n/a |
| N49 | every service `new` takes the adapter, generic | api.txt, FACTORIES; `profiling.py static domain/plan` | Builder |
| N50 | `PlanPoint` and its From on the listing; no `PointName(` outside types.rs | api.txt, PlanPoint; `git grep -n 'PointName(' -- src` only in lower/types.rs | Builder |
| N51 | no point in a per-element loop | NOT MEASURED AT A POINT lines of item 6 | Builder |
| N52 | swappable parts injected | `Passes`, `Partition` through `LowerEnv` (spec.md section 9 rows 6, 10) | Builder |
| N53 | only edges pick the tools | no `ryo_profile`, real tool, clock or span in src; `profiling.py static` | Builder |
| N54 | zero cost off | G1 and all G4–G6 plain-image, twin, install and feature checks in I15 | Integrator |
| N55 | per-step points have a landing gate | n/a: no per-step point | n/a |
| N56 | brief has its PROFILE item | item 6 and I11–I16; B4 runs profiling.py static and check-workorders.py | Builder |
| N57 | IMPORTS and MAY IMPORT name measure | sheet.md section 9 IMPORTS; item 6 MAY IMPORT | Builder |
| N58 | no withdrawn design on the listing | `profiling.py static` | Builder |
| N59 | complete profile evidence | I12–I14 join build, crate bench, workload and zero-file by ryo_plan; reconcile every kind, component and entered point to raw captures | Integrator |

## 5. Done when

9. DONE WHEN:

Run in Bash. From the product checkout root set
`C=/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`.
B1–B4 run in the assembled crate workspace.

Run the integration blocks in order in one Bash session with `set -eu -o pipefail`.
Supply the verified REPLAY_GATE_CONFIG from the paired reference replay bundle (gate-nocopy.md §8.1).

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-plan --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | exits 0 with an empty diff |
| B3 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-plan --no-fail-fast` | none ignored; each failing test panics at a stub's `todo!()` (a path under the stub workspace) and build-notes.md lists it by name as STUB-GAP |
| B4 | the PROFILE item and the listing agree | `python3 "$C/checks/profiling.py" static domain/plan && python3 "$C/checks/check-workorders.py"` | exits 0 with no diagnostics |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-plan -sss > /tmp/ryo_plan.api && \
  python3 $C/checks/listing-diff.py ryo_plan /tmp/ryo_plan.api
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

These need real dependencies, the tree-built tm or images (BUILD.md section 3 step 3 says why).

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv row of this crate passes against the real crates | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-plan` | the rows whose destination is in this crate pass, by name; none ignored |
| I2 | the crate imports exactly its seven Ryo crates | see I2 below | prints exactly the eight package names with idiomatic-sh-ryo- prefix: measure, operators, plan, relations, ryoql, symbols, table, tree |
| I3 | build 139's lowering, cut, merge and kind refusal live only in this crate | see I3 below | exits 0; no duplicate implementation in another crate |
| I4 | projected headings and side refusals | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-plan --lib judge_preserves_projected_headings_and_side_refusals` | one test passes, checking 26 heading and three refusal cases |
| I5 | historical located refusals | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-plan --lib judge_preserves_located_refusals` | one test passes, checking all 18 plan-owned cases |
| I6 | Tastemaker passes on the item 8 entries | `tm check crates/ryo` | zero violations |
| I7 | instructions within +0.2% of build 139 (gate G1) | see I7 below | no BREACH line: CRATE ryo_plan (where at least 1% of build 139's total) and TOTAL within +0.2% (after `price-line-run.py` wrote the tag) |
| I8 | allocator calls within +0.5% of build 139 (gate G3) | see I8 below | MALLOC no more than +0.5% on each and no BREACH line |
| I9 | peak (G2), one-worker CPU and start-up for all three languages hold | see I9 below | each cell's median no worse than build 139's x (1 + NF) (gate-outcome.md, NF from a fresh reference self-window) |
| I10 | the twelve workloads' findings equal build 139's | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $(git rev-parse HEAD)` | prints PASS for every step and exits 0 |
| I11 | the crate bench runs at N and 4N | `cargo bench --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-plan --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I12 | build and run evidence | see I12 below | exits 0; every directory contains nonempty by-crate.json and its raw captures |
| I13 | joined evidence | see I13 below | exit 0 per workload; positive attributed ryo_plan samples, zero domain I/O and syscalls, complete components, build units and linked images |
| I14 | point evidence | see I14 below | exit 0; verify each entered point, library and tool with original meter.txt, trace and supporting raw artifacts |
| I15 | plain images and default install | see I15 below | G4–G6 each exits 0 with the plain, metered and install controls of gate-nocopy.md §8 |
| I16 | lower and judge tool receipts | see I16 below | each case produces one outcome of the expected kind; each entered plan point reports its own allocation, heap and counts rows |

```bash
# I2: the crate's direct Ryo dependencies.
cargo tree --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-plan --edges normal --depth 1 | grep -o 'idiomatic-sh-ryo-[a-z_-]*' | sort -u
# I3: build 139's names of the moved code appear nowhere else.
test -d crates/ryo/crates/domain/idiomatic-sh-ryo-plan/src
if rg -n '(struct SharedSteps|fn (query_parts|query_batch|from_typed))\b' crates/ryo/crates \
  --glob '**/src/**/*.rs' --glob '!**/idiomatic-sh-ryo-plan/**'; then exit 1; else test "$?" -eq 1; fi
# I7: use the verified image bundles, paired trace tag and pricing environment from gate-nocopy.md §8.1.
test -s "$C/gate-nocopy.md"
# Run its setup and price_g1 in the same Bash session at the candidate root.
source <(sed -n '/^set -eu -o pipefail$/,/^```$/ { /^```$/q; p; }' "$C/gate-nocopy.md")
source <(sed -n '/^price_g1() (/,/^)/p' "$C/gate-nocopy.md")
price_g1
# Expected: all five mapped workloads pass, positive verified Ir, qualifying groups and TOTAL within +0.2%.

# I8: use the same verified G1 traces, including Root.
test -d "$RUN"
source <(sed -n '/^price_g3() (/,/^)/p' "$C/gate-nocopy.md")
price_g3
# Expected: positive old and entry MALLOC per pass on all five workloads, median increase <=0.5%, exit 0.

# I9: run a fresh self-window and candidate comparison under the gate locks.
test -d "$OUTDIR"
source <(sed -n '/^gate_window() (/,/^)/p' "$C/gate-outcome.md")
gate_window "$OUTDIR" "$REV"
# Expected: GATE-COMPARE PASS. Rerun a noise-only result with its validated calibration tag.

# I12: after the benchmark image build, collect the build profile first, then the designated run profiles.
test -s "$C/profiling.md"
set -eu
CAP=$(mktemp -d)
benchmark-collector build-profile --out "$CAP/build"
benchmark-collector profile crate:ryo_plan --by-crate --observers all --out "$CAP/bench"
for pair in vec:fastapi vec:dagster vec_ts:hono vec_rust:ripgrep tm:root; do
  image=${pair%:*}
  work=${pair#*:}
  benchmark-collector profile "image:$image" "$work" --by-crate --observers all --out "$CAP/$work"
  benchmark-collector profile "image:$image" zero-file --by-crate --observers all --out "$CAP/zero-$work"
done
# Expected: build-only P39/P40, bench measures at N/4N and separate raw observer files for each request.

# I13: join every source role with its raw files in place. An unrelated workload cannot fill a missing sample.
for work in fastapi dagster hono ripgrep root; do
  python3 "$C"/benchmarks/verify.py matrix-set "$CAP/build" "$CAP/bench" "$CAP/$work" "$CAP/zero-$work" ryo_plan
done
# Expected: no diagnostics, ryo_plan P6 > 0 per exercising workload, P12 from its zero-file run.
# Match P39 bytes to every linked image, P40 seconds to the compilation unit, and P21 to allocator receipts.

# I14: verify the original metered workload; exercise the outcome fixture for both accepted and refused decisions.
benchmark-collector profile image:vec_metered fastapi --by-crate --observers native --out "$CAP/metered"
python3 "$C/benchmarks/verify.py" meter "$CAP/metered"
cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-plan plan_enters_every_point
# Expected: exactly one passing point test and five distinct kit rows per entered point with the trace finalized.
# For separate allocation/heap, instruction and sample receipts follow profiling.md §9.2 and its dedicated captures.
# Reject missing, duplicate, nonfinite or wrong-kind/unit/library/target/component rows and empty raw artifacts.

# I15: use the exact G4–G6 definitions after I7 in the same Bash session.
test -s "$OUTDIR/revision"
source <(sed -n '/^image_dir=$(mktemp -d)$/,/^symbols() /p' "$C/gate-nocopy.md")
source <(sed -n '/^clocks() /p; /^install_g6() (/,/^)/p' "$C/gate-nocopy.md")
symbols && clocks && install_g6
# Expected: readable symbol tables, zero forbidden symbols, matching plain/twin receipts, only ryo installed.

# I16: run these cases with the joined profiler binaries on PATH, one CPU and the CLI sample root.
test -d "$CAP"
sample=$(mktemp -d)
printf 'def sample():\n    pass\n' > "$sample/sample.py"
valid='let f = select * from "function"; emit f subject "file" key("span");'
bad='let n = select * from "syntax-tree" where kind = "functoin"; emit n subject "file" key("span");'
for op in run validate; do
  args=()
  if [[ $op == run ]]; then args=(--root "$sample"); fi
  for answer in accepted refused; do
    query=$valid
    expected=0
    if [[ $answer == refused ]]; then query=$bad; expected=2; fi
    for tool in counts allocations heap; do
      bin=ryo-profile
      if [[ $tool != counts ]]; then bin=ryo-profile-alloc; fi
      status=0
      taskset -c 4 "$bin" --tool "$tool" query "$op" "${args[@]}" --text "$query" 2> "$CAP/$op-$answer-$tool" || status=$?
      test "$status" -eq "$expected"
    done
  done
done
python3 - "$CAP" <<'PYPROFILE'
import sys
from pathlib import Path
root = Path(sys.argv[1])
for op, point in [('run', 'plan.lower'), ('validate', 'plan.judge')]:
    for answer in ['accepted', 'refused']:
        captures = {}
        for tool in ['counts', 'allocations', 'heap']:
            events = {}
            for line in (root / f'{op}-{answer}-{tool}').read_text().splitlines():
                row = line.split(chr(9))
                if row[:1] != ['METER'] or len(row) < 5 or row[2] != 'ryo_plan':
                    continue
                assert row[3] == tool and row[1] not in events, row
                fields = dict(item.split('=', 1) for item in row[4:])
                assert len(fields) == len(row[4:]) and int(fields['calls']) > 0, row
                events[row[1]] = fields
            assert point in events, (op, answer, tool, point)
            captures[tool] = events
        counts = captures['counts']
        assert int(counts[point]['outcome.' + answer]) == 1
        other = 'refused' if answer == 'accepted' else 'accepted'
        assert int(counts[point].get('outcome.' + other, 0)) == 0
        for tool, keys in [('allocations', ['allocs', 'alloc_bytes']),
                           ('heap', ['live_bytes', 'live_blocks', 'peak_bytes', 'peak_growth_bytes'])]:
            assert captures[tool].keys() == counts.keys()
            for name, fields in captures[tool].items():
                assert int(fields['calls']) == int(counts[name]['calls'])
                assert all(int(fields[key]) >= 0 for key in keys)
PYPROFILE
# Expected: no verifier output, all four exact outcome counts and balanced per-point tool inventories.

```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in C/domain/plan/build-notes.md.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add a public item that is not in api.txt; remove no contract |
| keep a second lowering, or run a typed check on a lint load (spec.md section 10 row 9) |
| share steps across incompatible catalogs in `lower`, or merge split plans anywhere but `logical` (M9) |
| build a PassesService or PartitionService inside LowerService |
| compute the cut from a run (`exec.schema`) instead of `OperatorCatalog::shape`; add a per-call read to operators for the cut |
| change a refusal text |
| import language, matching, values or executor |
| hold Compare, Catalog, OperatorCatalog, Passes or Partition as `dyn` |
| use `Option` in a public signature, a bare primitive, or `#[allow]`, `#[expect]` or an allowlist entry |
| time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool inside the crate |
| put a point inside a per-cell, per-row, per-element or per-token loop |
| touch anything outside your crate folder, the files moves.tsv names, and build-notes.md; edit a contracts page |
| `rm` with a glob |
