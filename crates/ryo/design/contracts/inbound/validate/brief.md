# Build inbound/validate

BEAD: ryo-fmx3.1.13.23.5.22            WORKTREE: /workspaces/ryo-build/validate
BRANCH: claude/ryo-tree-validate            PR BASE: claude/ryo-tree-programs
CRATE: crates/ryo/crates/inbound/idiomatic-sh-ryo-validate  (library ryo_validate)

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.22 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.24 | the spec this build follows (spec.md section 0) | open |
| none yet | any follow-up found while building (one per item in build-notes.md) | none |

## 1. Inputs

The crate takes one RyoQL query and says whether it is valid against Ryo's relations, the host's relations and the
linked languages' kinds; when it is, it reports what the query uses (relations, operators, plan steps). It lowers,
checks and judges nothing itself: it composes ryoql's check and plan's judgement. Its callers are the SDK's
`query::validate`, the command line's `query validate`, and the SDK's wording of a refused lint rule (through lint's
`RefusalPort`). Today it is 119 lines in core (`inbound/use_cases/validate/`) handing everything to the query language's
`typecheck_kinds`.

Paths used below:

| Name | Path |
|---|---|
| C | /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts |
| $EVIDENCE | /workspaces/ryo-poc-evidence/next |

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions |
| api.txt | the exact public interface (36 public lines above NO LONGER PUBLIC: 22 USE CASES, 6 PORTS, 8 FACTORIES) |
| moves.tsv | every file or range to move, from where, and how it changes (41 rows) |
| tests.tsv | every test that must pass (17 rows) |
| sheet.md | the evidence: 5b types, 5c what the implementation does (kinds, check, judge, map each answer), 5d how it is built, 5t Files, 6 proof, 9 checks, Profiling |
| fit.rs | the compile probes: the moved body, the located diagnostic, the fakes and adapters over the listed ports |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 C/checks/stub-workspace.py C <out>`
3. Make the crate its own workspace root, each Ryo dependency an absolute path into `<out>`, build 139's lock beside it,
   offline. Both manifests enable measure/fixtures for the recorder.

| Dependency kind | Crates |
|---|---|
| Ryo crates imported (7) | table, relations, operators, ryoql, plan, language, measure |
| Outside crates | thiserror (build 139's version) |
| Isolated dev-dependencies | generated measure with fixtures, divan |
| Integration dev-dependencies | product measure with fixtures, divan |

Decisions in force (spec.md section 10; DECISIONS.md 18.1 to 18.9):

| # | Decision |
|---|---|
| 1 | validate takes the language port for kinds and linked declarations |
| 2 | `Uncompilable` is built again from `PlanError::Unplanned`/`Admission`/`MissingEmit` with the whole text as its place, plus a new oracle row; the variant stays in validate, the SDK and the command line |
| 3 | a refused lint rule is worded through lint's `RefusalPort`, asked only for a rule lowering refused; the SDK edge implements it over validate (lint does not import validate); `ryo query validate` always runs the full typed check (owner D3) |
| 4 | a written `join` stays a reportable operator name; the report keeps the written operator words (`OperatorCatalog::word`), not the bytes |
| 5 | the SDK re-exports this crate’s types and located Display; the CLI renders inner diagnostic text |
| 6 | the oracle's 29 refusals and 2 accepted rows are proved equal in meaning (kind, message, span, origin; the reports by word) by the generator, not in bytes |
| 7 | a request with observations goes to `judge` with the linked vocabularies; `judge` runs no kind check for it |
| 8 | `PlanError::UnplannedPack` maps as `Unplanned`, to `Uncompilable` |
| 9 | the kinds are asked first, on every call, as build 139 |

## 2. Success criteria

| ID | Criterion | Pass | Command | Who |
|---|---|---|---|---|
| S1 | compiles clean (`cargo check --all-targets --all-features`, `-Dwarnings`) | exit 0, 0 warnings | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-validate --all-targets --all-features --offline` | Builder (stubs), Integrator (.26) |
| S2 | public interface equals api.txt | prints nothing (36 public lines) | `cargo public-api` and `listing-diff.py ryo_validate` (section 5) | Builder |
| S3 | every tests.tsv test passes | 10 in-crate tests by name, 2 oracle tests, the SDK's validate tests, 0 ignored | `cargo test -p idiomatic-sh-ryo-validate --features fixtures`; the oracle in tools/benchmark; the SDK seam | Builder (stub-free), Integrator |
| S4 | checklist A to N | every line PASS or `n/a` with its reason | section 4 | Builder, Integrator |
| S5 | findings identical to build 139 | validate does not affect findings (a refused rule's wording only); tools/benchmark compares both accepted reports by ryo::query::operator_word and all 31 oracle answers equal in kind, message, span and origin, row for row, by the oracle's generator (decision 6) | `cargo test --manifest-path tools/benchmark/Cargo.toml --test validate_contract` | Integrator (.26) |
| S6 | G1 instructions, this crate | +0.2% or less on each of fastapi, dagster, hono, ripgrep, root that reaches it (gate-nocopy.md:13; below 1% of a bench's total it is judged inside the total) | `PRICE_BY_CRATE=1 price-root-split.py`, CRATE ryo_validate against build 139's core validate functions (crate map from moves.tsv) | Integrator (.26) |
| S7 | G1 program total | +0.2% or less (gate-nocopy.md:13) | TOTAL line of the same run | Integrator (.26) |
| S8 | G3 allocator calls | no workload more than build 139 +0.5% (gate-nocopy.md:15) | `price-malloc-calls.py` | Integrator (.26) |
| S9 | bar-table cells | no cell worse: stored bytes <= median(b139) + NF bytes; other cells <= median(b139) x (1 + NF), b139 re-measured in the same window, medians of three passes, NF the noise floor measured on build 139 (gate-outcome.md:40-55); none of its own | `gate-window.py`, `gate-compare.py` | Integrator (gate .27) |
| S10 | Asymptote ratchet | `performance query/validate cpu-ms best 0.022` holds (crates/ryo/.asymptote/operations/bf77391c...lock:7) | the command line's bench | Integrator (.26) |
| S11 | per-step seams | n/a: no per-step point | n/a | n/a |
| S12 | expected improvements | n/a: none of its own (perf-gains.tsv names no row for validate; gate-outcome.md assigns none) | n/a | n/a |

## 3. Steps

1. CREATE THE CRATE

   Cargo.toml (package `idiomatic-sh-ryo-validate`, library `ryo_validate`):
   - `[dependencies]`: `idiomatic-sh-ryo-{table,relations,operators,ryoql,plan,language,measure}`, `thiserror`.
   - `[features]`: `fixtures` only (test-only).
   - `[dev-dependencies]`: divan and measure with `features = ["fixtures"]` in both manifests.
   - `[[bench]] name = "performance"`, `harness = false`, `required-features = ["fixtures"]` (it runs over the ports'
     fakes).

   Source tree (sheet 5t Files):

   ```text
   idiomatic-sh-ryo-validate/
   ├── Cargo.toml                          # the manifest of item 1
   ├── src                                # the library's source
   │   ├── lib.rs                          # pub mod inbound; pub mod outbound; flat pub use of ValidateRequest, ValidateReport, ValidateError, CheckPort, JudgePort
   │   ├── cases.rs                        # the shared case runner (#[cfg(test)])
   │   ├── inbound.rs                      # mod lines only
   │   ├── inbound                        # the use case the crate offers
   │   │   ├── use_cases.rs                # pub mod validate;
   │   │   └── use_cases                  # one folder per use case
   │   │       ├── validate.rs             # mod lines; #[cfg(test)] mod use_case_test;
   │   │       └── validate               # the validate use case
   │   │           ├── interface.rs        # ValidateUseCase
   │   │           ├── use_case.rs         # ValidateUseCaseImpl, ValidatePorts
   │   │           ├── types.rs            # ValidateRequest, ValidateReport, ValidatePoint
   │   │           ├── errors.rs           # ValidateError
   │   │           └── use_case_test.rs    # the restated verdict tests over the fakes
   │   ├── outbound.rs                     # pub mod check; pub mod judge;
   │   └── outbound                       # the ports the crate needs, each with its adapter
   │       ├── check.rs                    # mod lines only
   │       ├── check                      # the check port and its RyoQL adapter
   │       │   ├── interface.rs            # CheckPort
   │       │   ├── factory.rs              # ryoql(C)
   │       │   ├── adapters.rs             # mod lines only
   │       │   ├── adapters               # one folder per adapter
   │       │   │   ├── ryoql.rs            # mod lines only
   │       │   │   └── ryoql              # the adapter over RyoQL's check
   │       │   │       ├── adapter.rs      # CheckRyoqlAdapter, passes Check::check and Check::locate through
   │       │   │       └── adapter_test.rs # the adapter against the port contract
   │       │   ├── fixtures.rs             # mod lines only
   │       │   └── fixtures               # fixtures for the port contract
   │       │       ├── fake.rs             # the scripted, recording fake
   │       │       └── contract.rs         # the port contract every implementor runs
   │       ├── judge.rs                    # mod lines only
   │       └── judge                      # the judge port and its plan adapter
   │           ├── interface.rs            # JudgePort
   │           ├── factory.rs              # plan(L)
   │           ├── adapters.rs             # mod lines only
   │           ├── adapters               # one folder per adapter
   │           │   ├── plan.rs             # mod lines only
   │           │   └── plan               # the adapter over the plan's lower
   │           │       ├── adapter.rs      # JudgePlanAdapter, passes Lower::judge through
   │           │       └── adapter_test.rs # the adapter against the port contract
   │           ├── fixtures.rs             # mod lines only
   │           └── fixtures               # fixtures for the port contract
   │               ├── fake.rs             # the scripted, recording fake
   │               └── contract.rs         # the port contract every implementor runs
   ├── tests                              # integration tests
   │   └── points.rs                       # validate_enters_every_point
   └── benches                            # the PROFILE bench
       ├── performance.rs                  # the divan main
       └── performance                    # one folder per measured method
           └── validate                   # the validate use case's bench
               └── bench.rs                # validate/validate over the ports' fakes, at N and 4N calls
   ```

2. MOVE THE CODE (moves.tsv, 41 rows)

   Counts by kind: rewritten 27, path-only 3, signature 3, restored-main 3, left-behind 3, new 2 = 41.

   | Destination concept | Source -> destination | Kind | What changes |
   |---|---|---|---|
   | crate root (4) | new -> Cargo.toml, src/lib.rs, src/inbound.rs, src/outbound.rs | rewritten | as item 1 |
   | crate root (1) | 2a207464c core/src/cases.rs (copy; lint moves the original) -> src/cases.rs | path-only | none |
   | inbound/use_cases (1) | 2a207464c core/src/inbound/use_cases.rs:8 -> use_cases.rs | rewritten | only `pub mod validate;` |
   | use_cases/validate: module and trait (2) | 2a207464c core .../validate.rs, validate/interface.rs -> same | path-only | module file adds `#[cfg(test)] mod use_case_test;`; trait text byte-identical, only `use` lines re-pointed |
   | use_cases/validate: types, errors (3) | 2a207464c core .../validate/types.rs, values domain/descriptions/types.rs:205-214 -> types.rs; core .../validate/errors.rs -> errors.rs | signature | `ValidateRequest` adds named schemas, types from their owners (`text: RyoQlQuery`, `observations: BoundObservationInput`, `hosted: HostedRelation`); `ValidateReport` moves here, `steps: ryo_operators::StepCount`; three variants kept, `UnknownKind { reason: RefusalMessage, origin: Attribution }` |
   | use_cases/validate: the body (2) | 2a207464c core .../validate/use_case.rs; sdk resources/query/validate/schemas.rs:152-162 (`fn invalid`) -> use_case.rs | rewritten | `ValidateUseCaseImpl::new(ValidatePorts { check, judge, language, instruments })`; body is sheet 5c: the kinds first, merge named declarations, check -> judge -> summary on success; map each `PlanError`; `Uncompilable` built from `PlanError::Unplanned`/`MissingEmit`/`Admission`/`UnplannedPack` with the span 0..whole root text |
   | use_cases/validate: tests (3) | f4ae3bd802 core .../validate/use_case_test.rs, acceptance.rs, acceptance.feature -> use_case_test.rs | restored-main | restated over fakes of `CheckPort`, `JudgePort` and local ScriptedLanguage; the 2 scenario outlines (5 rows) become rows of `succeeds` and `refuses` |
   | outbound/check (10) | new -> check.rs, check/{interface,factory,adapters}.rs, adapters/ryoql.rs, adapters/ryoql/{adapter,adapter_test}.rs, fixtures.rs, fixtures/{fake,contract}.rs | rewritten | `CheckPort { check, locate, summary }`; private `CheckRyoqlAdapter` passing `ryo_ryoql::Check::{check, locate, summary}` through; a scripted, recording fake; its contract |
   | outbound/judge (10) | new -> judge.rs, judge/{interface,factory,adapters}.rs, adapters/plan.rs, adapters/plan/{adapter,adapter_test}.rs, fixtures.rs, fixtures/{fake,contract}.rs | rewritten | `JudgePort::judge`; private `JudgePlanAdapter` passing `ryo_plan::Lower::judge` through (generic: `Lower` is not object safe); fake; contract |
   | benches (2) | new -> benches/performance.rs, benches/performance/validate/bench.rs | new | `validate/validate` through `new` with `InstrumentsOff::new()` and the ports' fakes (they answer by script, so one accepted query, three judged steps and one summary per call), at N and 4N calls |

   LEFT BEHIND (3 rows):

   | Source | Why |
   |---|---|
   | 2a207464c sdk resources/query/validate/schemas.rs:1-30,47-51,68-72,90-94,129-151,163-318 | the SDK's 318-line mapping goes: the SDK re-exports this crate's types (decision 5; edges/sdk work order); only `fn invalid` comes here |
   | f4ae3bd802 execution outbound/query_language/interface.rs | main's `QueryLanguagePort`, deleted at fd6122c42a, not restored |
   | f4ae3bd802 execution inbound/use_cases/metadata/interface.rs | main's `MetadataUseCase::kind_refusal`, replaced by plan's `judge` |

   Also not carried (other crates' rows): query_language typecheck/use_case.rs:135-174, keeper.rs, service.rs `refused`
   (to ryoql and plan); values `StepCount` (to domain/operators).

3. MATCH THE INTERFACE (api.txt, 36 lines)

   | Group | Count | What |
   |---|---|---|
   | USE CASES | 22 | `ValidateUseCase::validate(ValidateRequest) -> Result<ValidateReport, ValidateError>`; `ValidateRequest { observations, text, hosted, named }` deriving `Clone, Debug, PartialEq, Eq`; `ValidateReport { relations, operators, steps }` deriving `Clone, Debug, PartialEq, Eq`; `ValidateError { Refused { error }, Uncompilable { error }, UnknownKind { reason, origin } }` deriving `Clone, Debug, PartialEq, Eq`, with Error and the located Display of spec 5.4; `ValidatePoint { Validate, Kinds, Check, Judge, Locate }` with `From<ValidatePoint> for PointName` and its derives |
   | PORTS | 6 | `CheckPort { check(QueryRequest) -> Result<CheckedQuery, CheckError>, locate(&CheckedQuery, QueryView) -> Attribution, summary(&CheckedQuery) -> QuerySummary }`, `JudgePort::judge(&CheckedQuery, &KindVocabularies) -> Result<JudgedQuery, PlanError>` |
   | FACTORIES | 8 | `ValidateUseCaseImpl<I>` with `new(ValidatePorts<I>)`, `Debug`, its `ValidateUseCase` impl; `ValidatePorts<I> { check: Arc<dyn CheckPort>, judge: Arc<dyn JudgePort>, language: Arc<dyn LanguagePort>, instruments: I }`; `check::factory::ryoql(C)`, `judge::factory::plan(L)` |

   Must NOT be public (NO LONGER PUBLIC, 13 lines): the adapters `CheckRyoqlAdapter`, `JudgePlanAdapter` (`pub(crate)`),
   the old `ValidateUseCaseImpl`/`ValidatePorts` without the kit, both old `new` signatures, values' `ValidateReport`
   and `StepCount`, `typecheck_kinds`, `refused`, `QueryLanguagePort`, `kind_refusal`. Derive-generated impls are not
   compared (A7).

4. WIRE ITS DEPENDENCIES

   a) Constructors and factories

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `ValidateUseCaseImpl::new(ValidatePorts<I>)` | `check: Arc<dyn CheckPort>`, `judge: Arc<dyn JudgePort>`, `language: Arc<dyn ryo_language::LanguagePort>`, `instruments: I: ryo_measure::instruments::interface::Instruments` | edges/sdk (`query::validate`, the lint `RefusalPort`), edges/cli (`query validate` and its bench) |
   | `check::factory::ryoql<C: ryo_ryoql::Check>(C) -> impl CheckPort` | ryoql's check service | the edges |
   | `judge::factory::plan<L: ryo_plan::Lower>(L) -> impl JudgePort` | plan's lower service | the edges |

   The three ports use form C. Each method runs at most once per request. Only the kit is generic.

   In each real adapter contract use the TestEnv marker and constructors in fit.rs. Set Instruments to InstrumentsOff,
   Syntax to SyntaxService<TestEnv>, Catalog to CatalogService, Operators to OperatorCatalogService<InstrumentsOff>.
   LowerEnv also sets Description and Terms to their default services, Compare, Passes and Partition to their
   InstrumentsOff services. Build SyntaxService with the kit; CheckService with syntax, catalog, operators and kit.
   Build LowerService with compare, catalog, description, terms, operators, passes, partition and kit. Use each listed
   factory. Build the checked query by passing the case’s QueryRequest through the real check adapter before judge.

   In outbound/check/fixtures/fake.rs construct ScriptedLanguage::new(kinds, connections, log) under test or fixtures.
   Give all three fakes the same ordered call log. Script zero vocabularies independently of explicit named schemas.
   Make the two adapter module paths and constructors pub(crate) so the sibling factories can construct them.
   ValidatePorts Debug uses debug_struct("ValidatePorts").finish_non_exhaustive() with only I: Instruments.

   b) Never built or reached for by validate itself: ryoql's or plan's service (handed in behind the ports), a language
   registry, a store, a scheduler, a clock, a global or static, an `Instruments` adapter. No state kept between calls.

   c) No config flags: no cargo feature but the test-only `fixtures`, no environment read, no mode or boolean argument,
   no cfg switch. Build 139 had none in this code; spec.md section 9 touch validate only through F15 (its `fixtures`
   feature listed in `test-only-features`). Swappable parts it takes instead: the check (`CheckPort`), the judge
   (`JudgePort`), the language port.

   d) Measuring

5. WRITE THE TESTS (tests.tsv, 17 rows)

   All rows: restated 5, new 12 = 17. In this crate: 13 rows (restated 5, new 8): 10 test functions (the 2 scenario
   outlines are rows of `succeeds` and `refuses`) and the bench row. Elsewhere: 2 oracle tests in tools/benchmark (they
   read benchmark packs), 1 in the SDK's `tests/validate_contract.rs`, 1 listing row (checks, every gate).

   | What it proves | File | Tests |
   |---|---|---|
   | the verdicts (main's 3 tests, 24 rows, plus the 2 outlines' 5 rows and the two SDK schemas_test functions) | validate/use_case_test.rs | succeeds, refuses, fails, Scenario Outline: validate succeeds (rows of succeeds), Scenario Outline: validate refuses (rows of refuses) |
   | empty vocabularies (promise 6) | validate/use_case_test.rs | no_language_linked_asks_no_kind |
   | AB/BA on one service per ordering: front refusal calls kinds, connections, check only; success adds judge and summary; UnknownKind adds judge and locate | validate/use_case_test.rs | each_collaborator_is_crossed_once_per_request |
   | port contracts | check adapter_test.rs, check fixtures/contract.rs, judge adapter_test.rs, judge fixtures/contract.rs | check_ryoql_adapter_passes_the_contract, check_fake_passes_the_contract, judge_plan_adapter_passes_the_contract, judge_fake_passes_the_contract |
   | points (N42) | tests/points.rs | validate_enters_every_point (over `RecordingInstruments::new()`) |
   | bench (N36) | benches/performance/validate/bench.rs | validate/validate over the ports' fakes |
   | the oracle, 31 rows (benchmarks owns it) | tools/benchmark/tests/validate_contract.rs | query_validate_answers_the_contract_the_oracle_records, a_kind_no_linked_language_has_is_refused_where_the_comparison_is_written |
   | neutral refusals and main's 17 operator-example rows (edges/sdk owns it) | crates/edges/idiomatic-sh-ryo-sdk/tests/validate_contract.rs | validate_refuses_each_construct_from_its_own_query, validate_accepts_each_operator_example |
   | listing: one entry, no state | checks (every gate) | listing-diff.py |

   Planted bugs these catch: a check refusal mapped to the wrong variant; a judge refusal swallowed; the unknown kind's
   origin dropped; `reads`/`operators` from the wrong program; `steps` not `JudgedQuery.steps`; `PlanError::Refused`
   mapped to anything but `Refused`; an `Uncompilable` span other than the whole root text. No allocation test: this
   crate
   passes no table value (sheet 9).

6. PROFILE
   MAY IMPORT: table, relations, operators, ryoql, plan, language, measure; dev: idiomatic-sh-ryo-measure with features
      ["fixtures"] (RecordingInstruments)
   TAKES INSTRUMENTS: `ValidateUseCaseImpl::new`, `I: ryo_measure::instruments::interface::Instruments` (generic, never
      dyn); the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and every gate image)
   POINTS: `validate.validate` (`Validate`); `validate.validate.kinds` (`Kinds`); `validate.validate.check` (`Check`);
      `validate.validate.judge` (`Judge`); `validate.validate.locate` (`Locate`)
      OUTCOMES (`instruments.outcome(point, OutcomeName::from(name))`, constants of types.rs): at `validate.validate`: `valid`,
         `refused`, `uncompilable`, `unknown_kind`
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own);
      measured out of process by crate
      tokens and grammar inside the check: none: per-token
      the adapter factories `check::factory::ryoql(C)` and `judge::factory::plan(L)` take no kit: each adapter only
         passes the call through; its crossing is measured at `validate.validate.check`, `validate.validate.locate` and
         `validate.validate.judge`, and its work inside ryoql's and plan's services, which take their own kit
   SWAPPABLE PARTS: the check adapter over ryoql -> `ryo_validate::CheckPort` (injected); the judge adapter over plan ->
      `ryo_validate::JudgePort` (injected); the language port -> `ryo_language::LanguagePort` (injected)
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false, required-features = ["fixtures"]) through the public `new`
      with `InstrumentsOff::new()` and its `fixtures`: `validate/validate` over the ports' fakes, at N and 4N calls
      printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   DO NOT: time, count or trace anything outside the injected adapter; import ryo_profile; build an adapter or a tool
      inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined; repeated in item 9)
      cargo bench -p idiomatic-sh-ryo-validate --features fixtures --bench performance -- --sample-count 3   exits 0
         and prints the three growth measures for each bench
      benchmark-collector profile crate:ryo_validate --by-crate --observers all --out /tmp/ryo_validate-profile   exits
         0 and writes /tmp/ryo_validate-profile/by-crate.json
      python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static inbound/validate
         && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs
         /tmp/ryo_validate-profile --crate ryo_validate   prints nothing

7. HOLD THE PERFORMANCE

   | Perf gain it carries (perf row, what it is) | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | none (perf-gains.tsv names no row for validate) | rows 1, 8, 40 live in plan and programs; validate calls `judge` after check success for one query and blocks nothing | `JudgePort::judge` |
   | 52, teardown skipped (edges) | `ValidateUseCaseImpl` owns no store, cache or pool, only the three ports | `ValidatePorts` |

   Mechanisms it must not change: one path (check with ryoql, judge with plan; validate has no rule of its own); the
   step count is the plan's that runs; the languages are asked for their kinds once per call.

   How each perf criterion of the Success table is measured:

   | Criterion | Command and workload | Who |
   |---|---|---|
   | G1 crate and total | `PRICE_COMPARE_TAG=<tag> python3 $EVIDENCE/build/one-engine/scripts/price-line-run.py <rev> <images> cg fastapi dagster hono ripgrep root`, then the `PRICE_BY_CRATE=1` loop of item 9 | Integrator |
   | G3 | `python3 $EVIDENCE/build/one-engine/scripts/price-malloc-calls.py <tag> <project>` for each of the five | Integrator |
   | Asymptote ratchet | the command line's `performance` bench `query/validate` (crates/ryo/cli/benches/performance/query/validate/bench.rs:6 at build 139), compared by Asymptote's lock | Integrator |
   | bar cells | `gate-window.py` and `gate-compare.py` (gate-outcome.md:71-78) | Integrator (gate .27) |

   For performance/validate run the same scripted success at N and 4N calls, with identical input, workers and
   collector. Record tN/N, t4N/(4N) and 100*((t4N/(4N))/(tN/N)-1). The integrator invokes
   `cargo run --manifest-path tools/Cargo.toml -p idiomatic-sh-benchmark --bin benchmark-collector --
   bench crate:ryo_validate`
   through the benchmarks operation template. Check both rates and growth against the crate operation lock.

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Who |
   |---|---|---|---|---|
   | crate bench (divan) | `validate/validate` cost per query, flat from N to 4N | `cargo bench -p idiomatic-sh-ryo-validate --features fixtures --bench performance -- --sample-count 3` | exits 0, three growth measures; integrator records and checks performance/validate in crates/ryo/.asymptote/operations using benchmarks’ operation template and benchmark-collector bench crate:ryo_validate; compare both absolute per-call measures and growth on matched inputs | Integrator |
   | command-line bench `query/validate` and its ratchet | the end-to-end `query validate` call | Asymptote over the command line's `performance` bench | `cpu-ms` no worse than `best = 0.022` | Integrator |
   | the validate oracle | 31 recorded answers equal in kind, message, span, origin | `cargo test --manifest-path tools/benchmark/Cargo.toml --test validate_contract` | the 2 tests pass | Integrator |
   | Ruff linter bench (authored queries) | `ryo::query::validate` on every authored query, RUF100 without its observation refused | `cargo test --manifest-path crates/ryo/Cargo.toml -p idiomatic-sh-ryo-python-ruff-benchmark --benches --tests` | passes | Integrator (with .25) |
   | price line by crate | G1 for `ryo_validate` | the `PRICE_BY_CRATE=1` loop of item 9 | total <= +0.2%; apply crate bound only at >=1% reference share | Integrator |
   | allocation tests | none: validate touches no table and is not on the per-file path | n/a | n/a | n/a |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-validate` | idiomatic.arch/crate, include `crates/inbound/idiomatic-sh-ryo-validate` |
   | `nu-hex-validate` | idiomatic.arch/nu-hex 0.4.0, no plugins |
   | `internal-package-allowlist` | on `crates/inbound/idiomatic-sh-ryo-validate/Cargo.toml`: table, relations, operators, ryoql, plan, language, measure |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing` | tm-entries.md section 10c |
   | `test-only-features` | lists `idiomatic-sh-ryo-validate/fixtures` (F15) |

## 4. Checklist

Verify every line before you say done.

| # | Check | This crate's pass condition and how to verify it | Who |
|---|---|---|---|
| A1 | three public sections, then NO LONGER PUBLIC | api.txt sections USE CASES, PORTS, FACTORIES and NO LONGER PUBLIC in that order | Builder |
| A2 | one trait per use case, named like its dir | `ValidateUseCase` (validate/), one method `validate` | Builder |
| A3 | each port declared by its user | `CheckPort`, `JudgePort` in validate, their one user | Builder |
| A4 | an implementer has everything public | stub compile builds the adapters and fakes | Builder |
| A5 | everything else private | the 13 NO LONGER PUBLIC lines; adapters `pub(crate)` | Builder |
| A6 | one factory per adapter, only edges call them | `ryoql(C)`, `plan(L)` | Builder |
| A7 | built API equals api.txt | `listing-diff.py ryo_validate` prints nothing (item 9) | Builder |
| B1 | no public Option | `python3 C/checks/check-plain.py C` prints nothing for inbound/validate (`origin: Attribution`, not `Option<QueryOrigin>`) | Builder |
| B2 | no bare primitives | same script (`reason: RefusalMessage`, `steps: StepCount`) | Builder |
| B3 | one definition per concept | `python3 C/checks/check-types.py C`; `ValidateReport` defined here only | Builder |
| B4 | enums list variants, structs fields | stub compile | Builder |
| B5 | no layout word | no table, column, row or cell type in a signature | Builder |
| C1 | deps injected once through `new` | three ports and the kit in `ValidatePorts` | Builder |
| C2 | no store in a method | `python3 C/checks/check-di.py C` prints nothing | Builder |
| C3 | methods take only what they act on | `validate(request)` | Builder |
| C4 | generic injected types; env trait when over three | one type parameter (the kit); the three ports are form C | Builder |
| C5 | `dyn` only once per call | request-scale methods, each called at most once | Builder |
| C6 | only edges name concrete implementations | validate names traits only | Builder |
| C7 | fakes for each port; a test through fakes | use_case_test.rs over the check and judge fakes | Builder |
| D1 | spec matches namespace | `nu-hex` 0.4.0 (tm-entries.md:223) | Integrator |
| D2 | concept + primitive paths | `python3 C/checks/check-files.py C` prints nothing for inbound/validate | Builder |
| D3 | one trait per concept, no I/O in domain | the use case and two ports with adapters; no domain concept | Builder |
| D4 | file length; no catch-all names | every file well under the rule; no common/utils | Builder |
| D5 | imports per directions; IMPORTS = MAY IMPORT | `python3 C/checks/check-graph.py C`; Cargo.toml lists the seven Ryo crates | Builder |
| E1 | no open tm-entries.md section 5.15 row | V25, V51 FIXED | Integrator |
| E2 | entries exist | tm-entries.md:222-224 (allowlist with measure) | Integrator |
| E3 | old-path rules re-pointed | none hard-codes core's validate path | Integrator |
| E4 | new rules drafted | section 10 rules in tm-entries.md | Integrator |
| F1 | live gains name a listing item | none names validate (sheet 7) | Builder |
| F2 | hot data stays in the store | n/a: no cell crosses validate | n/a |
| F3 | allocation and crossing tests | `each_collaborator_is_crossed_once_per_request`; no allocation test (no table data) | Builder |
| F4 | perf section complete | the Success table: G1, G3, bar rule, ratchet, "none of its own" | Builder |
| G1 | benchmarks reaching it still build | the command line's `query/validate` bench, the Ruff authored-queries test, the oracle (item 7) | Integrator |
| G2 | stderr keys and events produced | n/a: no stderr key or tracing event is validate's | n/a |
| H1 | owns one thing | "the verdict on one RyoQL query" | Builder |
| H2 | each lever changes inside this crate | no lever of its own (L5, L6 are plan's and ryoql's) | Builder |
| I1 | no open choice; commands | `python3 C/checks/check-workorders.py C` prints nothing for inbound/validate | Builder |
| I2 | moves cover the concept | `python3 C/checks/coverage.py C` 0 failures | Builder |
| I3 | tests carried or explained | item 5; oracle to benchmarks, examples to the SDK | Builder |
| I4 | DONE WHEN commands run as written | each line of item 9 has arguments and result | Builder |
| I5 | contracts compile together | stub workspace cold check 0 errors 0 warnings | Builder |
| J1 | quotes match | `python3 C/checks/check-quotes.py C` 0 failures | Builder |
| J2 | ledger complete | `python3 C/checks/check-ledger.py C` 0 failures | Builder |
| J3 | summary matches listing | spec.md section 5: `ValidateUseCaseImpl<I>`, `ValidatePorts` with `instruments`, 6 crates | Builder |
| K1 | dataflow nodes match | dataflow.dot:40-48 against api.txt | Builder |
| K2 | `dataflow.py` passes | `python3 C/checks/dataflow.py C` 0 failures | Builder |
| K3 | probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace | Builder |
| L1 | no language concept | `python3 C/checks/leaks.py C` 0 leaks | Builder |
| L2 | no linter or rule concept | same | Builder |
| L3 | relations declared by languages | checks catalog, named, hosted and observation declarations | Builder |
| L4 | no benchmark pack read | the oracle lives in tools/benchmark; leaks.py, check-graph.py | Builder |
| M1 | new semantic relations fit | relations come through the catalog and `KindVocabularies`; no signature changes | Builder |
| M2 | no relation assumed parser-filled | validate reads declarations only | Builder |
| M3 | repository-wide answers reach rules | validate judges text only; nothing per file | Builder |
| M4 | a whole-program phase fits | nothing in validate's contract is per file | Builder |
| M5 | nothing semantic dropped | the report keeps relations, operators, steps | Builder |
| N1 | wall P1 | crate profile reports `P1-wall` (not a lint-path crate) | Integrator |
| N2 | CPU P2 | crate profile reports `P2-cpu` | Integrator |
| N3 | phase clocks | n/a: produces no phase clock (profiling.md:231) | n/a |
| N4 | start-up | n/a: start-up is sdk, cli, images (profiling.md:232) | n/a |
| N5 | warm and one edit | n/a (profiling.md:233) | n/a |
| N6 | CPU samples | `ryo_validate` in `P6-samples` of the crate's profile | Integrator |
| N7 | off-CPU | every point's clock row has `off_cpu_ns` | Integrator |
| N8 | call time | clock row per point: `calls cpu_ns self_cpu_ns wall_ns` | Integrator |
| N9 | latency | `p50_ns p90_ns p99_ns max_ns` per point | Integrator |
| N10 | thread utilisation | n/a: no workers (profiling.md:238) | n/a |
| N11 | start-up by crate | n/a: not on the zero-file start-up path (profiling.md:239) | n/a |
| N12 | instructions P13 | the `PRICE_BY_CRATE=1` loop: total <= +0.2%; same bound for crate only at >=1% reference share | Integrator |
| N13 | inclusive P14 | `ryo_validate` in `P14-inclusive`; counts rows carry `calls` | Integrator |
| N14 | cache misses | `ryo_validate` in `P15-cache-misses` | Integrator |
| N15 | branch misses | `ryo_validate` in `P16-branch-misses` | Integrator |
| N16 | hardware counters | cycles and IPC, or `unsupported` | Integrator |
| N17 | peak RSS | `P18-peak-rss` | Integrator |
| N18 | peak heap | `P19-peak-heap` | Integrator |
| N19 | heap at peak | `ryo_validate` in `P20-heap-at-peak` | Integrator |
| N20 | allocator calls | `ryo_validate` in `P21-alloc-calls`; G3 +0.5% | Integrator |
| N21 | allocated bytes | `ryo_validate` in `P22-alloc-bytes` | Integrator |
| N22 | allocations independent of N | n/a: once per query, not per file (profiling.md:250) | n/a |
| N23 | cell crossings | n/a: touches no cell (profiling.md:251) | n/a |
| N24 | retained bytes | n/a: execute's and the store's (profiling.md:252) | n/a |
| N25 | page faults | crate profile reports minor and major faults | Integrator |
| N26 | context switches | crate profile reports switches | Integrator |
| N27 | migrations | crate profile reports migrations | Integrator |
| N28 | syscalls | `ryo_validate` in `P29-syscalls` | Integrator |
| N29 | file bytes | `ryo_validate` in `P30-io-bytes`, 0 (no I/O) | Integrator |
| N30 | kept-store size | n/a: the cache's (profiling.md:258) | n/a |
| N31 | session counters | n/a: feeds no session counter (profiling.md:259) | n/a |
| N32 | node counters | n/a: counts no node runs (profiling.md:260) | n/a |
| N33 | rows in and out | counts rows carry `rows_in`, `rows_out` at the points | Integrator |
| N34 | outcomes | `valid`, `refused`, `uncompilable`, `unknown_kind` at `validate.validate`, constants in types.rs | Builder + Integrator |
| N35 | growth | bench at N and 4N with the three measures | Integrator |
| N36 | micro-bench | `[[bench]] performance` through `new` with `InstrumentsOff::new()` | Builder |
| N37 | rule compile times | n/a: compiles no rules (profiling.md:265) | n/a |
| N38 | binary size | `ryo_validate` in `P39-binary-bytes` | Integrator |
| N39 | compile time | `ryo_validate` in `P40-compile-s` | Integrator |
| N40 | tool: clock | clock row per point in the metered run; none with `InstrumentsOff` | Integrator |
| N41 | tool: allocations | allocations row per point | Integrator |
| N42 | tool: counts | counts row per point; `validate_enters_every_point` | Integrator |
| N43 | tool: trace | trace span per point | Integrator |
| N44 | tool: instructions | Callgrind at the points holds only them | Integrator |
| N45 | tool: samples | point markers in a perf run | Integrator |
| N46 | tool: heap | heap row per point | Integrator |
| N47 | tool: hardware | hardware row per point, or `unsupported` | Integrator |
| N48 | tool: run counters | n/a: validate feeds no build-139 run counter; the product passes `InstrumentsOff` | n/a |
| N49 | the kit in every service | `ValidateUseCaseImpl::new` takes `I`; `ryoql(C)`, `plan(L)` named under NOT MEASURED AT A POINT | Builder |
| N50 | typed points | `ValidatePoint` in validate/types.rs with `From<ValidatePoint> for PointName` | Builder |
| N51 | no point in a per-element loop | NOT MEASURED AT A POINT of item 6 | Builder |
| N52 | swappable parts injected | SWAPPABLE PARTS of item 6 (spec.md section 9) | Builder |
| N53 | only edges pick tools | `profiling.py static inbound/validate` prints nothing | Builder |
| N54 | zero cost off | product and gate images pass `InstrumentsOff`; G1, G5 | Integrator |
| N55 | per-step landing-gate line | n/a: no per-step point | n/a |
| N56 | PROFILE item complete | item 6; `profiling.py static inbound/validate` prints nothing | Builder |
| N57 | IMPORTS name measure | sheet IMPORTS and MAY IMPORT name `measure` | Builder |
| N58 | no withdrawn profiling design | none on the listing | Builder |
| N59 | crate in every per-crate measure | `profiling.py outputs /tmp/ryo_validate-profile --crate ryo_validate` prints no MISSING line | Integrator |

115 lines: 99 applicable, 16 n/a (F2, G2, N3, N4, N5, N10, N11, N22, N23, N24, N30, N31, N32, N37, N48, N55).

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-validate --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt | see B2 below | prints nothing and exits 0 |
| B3 | clippy is clean | `cargo clippy -p idiomatic-sh-ryo-validate --all-targets --all-features --offline -- -D warnings` | exits 0 with no warning |
| B4 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-validate --features fixtures --no-fail-fast` | every test that reaches no stub body passes, none ignored; each failing test panics at a stub's `todo!()` and build-notes.md lists it as STUB-GAP |
| B5 | source contains none of the three retired names below (flags and globals: manifest, DI and source review) | see B5 below | prints nothing |
| B6 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static inbound/validate` | prints nothing |

```bash
# B2: the public interface equals api.txt.
cargo public-api -p idiomatic-sh-ryo-validate -sss > /tmp/ryo_validate.api && python3 $C/checks/listing-diff.py ryo_validate /tmp/ryo_validate.api
# B5: source contains none of the three retired names below (flags and globals: manifest, DI and source review).
git grep -n 'typecheck_kinds\|QueryLanguagePort\|ryo_core' -- crates/ryo/crates/inbound/idiomatic-sh-ryo-validate
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | every tests.tsv test passes against the real crates | `cargo test -p idiomatic-sh-ryo-validate --features fixtures` | passes the 10 tests by name (succeeds, refuses, fails, no_language_linked_asks_no_kind, each_collaborator_is_crossed_once_per_request, check_ryoql_adapter_passes_the_contract, check_fake_passes_the_contract, judge_plan_adapter_passes_the_contract, judge_fake_passes_the_contract, validate_enters_every_point), 0 ignored |
| I2 | the validate oracle holds (31 answers) | `cargo test --manifest-path tools/benchmark/Cargo.toml --test validate_contract` | passes query_validate_answers_the_contract_the_oracle_records and a_kind_no_linked_language_has_is_refused_where_the_comparison_is_written (with the benchmarks build) |
| I3 | the SDK's validate seam passes | `cargo test -p idiomatic-sh-ryo-sdk --test validate_contract` | passes validate_refuses_each_construct_from_its_own_query and validate_accepts_each_operator_example (with the edges/sdk build) |
| I4 | the crate depends on exactly its listed crates | `cargo tree -p idiomatic-sh-ryo-validate -e normal --depth 1 --prefix none` | lists idiomatic-sh-ryo-validate itself, then exactly table, relations, operators, ryoql, plan, language, measure and thiserror, nothing else |
| I5 | Tastemaker passes on the crate | `(cd crates/ryo && ../../target/release/tm check)` | exits 0 with no finding under crates/inbound/idiomatic-sh-ryo-validate |
| I6 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-validate --features fixtures --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench; integrator checks the performance/validate operation lock as in item 7 |
| I7 | the crate appears in every per-crate measure | see I7 below | exits 0 and writes /tmp/ryo_validate-profile/by-crate.json |
| I8 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/ryo_validate-profile --crate ryo_validate` | prints nothing |
| I9 | instructions within +0.2% of build 139 (gate G1) | see I9 below | total <= +0.2% on all five workloads; crate <= +0.2% when its reference share is >=1%, otherwise total alone |
| I10 | allocator calls within +0.5% of build 139 (gate G3) | see I10 below | prints MALLOC lines within +0.5% and no BREACH line |

```bash
# I7: the crate appears in every per-crate measure.
benchmark-collector profile crate:ryo_validate --by-crate --observers all --out /tmp/ryo_validate-profile
# I9: instructions within +0.2% of build 139 (gate G1).
for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done
# I10: allocator calls within +0.5% of build 139 (gate G3).
for p in fastapi dagster hono ripgrep root; do python3 $S/price-malloc-calls.py "$(git rev-parse --short=9 HEAD)" $p || echo "BREACH $p"; done
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| add a public item or a file not on the sheet; remove no contract |
| lower, check or judge anything in this crate; keep state between calls |
| change the `ValidateUseCase` trait |
| import an application crate, another inbound crate, the store or a table type |
| use `Option` in a public signature, a bare primitive, an allow or expect attribute, or an allow list |
| add a cargo feature other than `fixtures`, an environment read, a mode argument or a cfg switch |
| skip, ignore or record as known a failing test |
| edit any other crate, a workspace manifest or lock, Tastemaker code, CI, `main` or a contracts page (fixes go in build-notes.md) |
| `rm` with a glob |
